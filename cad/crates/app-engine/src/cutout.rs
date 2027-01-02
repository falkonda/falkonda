//! What a laser, a torch or a jet of water has to cut out of a sheet for a body: the line around it, its openings, and what is only
//! drawn on it. Bent parts are laid flat first. What cannot be cut out of a sheet says why.
use ecad_say::{Said, say};
use crate::fault::Fault;
use crate::metal::{Bit, Metal, SKIN, area, border, points, unfold, within};
use crate::place::flat;
use app_sketch::{Piece, Point2};
use kern_math::{Frame, Vec2, Vec3};
use kern_occt::show::{Sits, lies, trace};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use kern_script::kernel::{Cancel, Ctx};

/// Ways around, or only along.
pub type Line = Vec<Bit>;
/// A part as it lies on the sheet. Its longest straight side goes along x, and its corner is in the beginning.
#[derive(Clone, Debug)]
pub struct Cutout {
    pub thick: f64,
    pub outer: Line,
    pub holes: Vec<Line>,
    /// Lines that are only drawn on it: shallow writing, seen from above.
    pub marks: Vec<Line>,
    /// Where it is bent afterwards, and whether upwards.
    pub bends: Vec<(Point2, Point2, bool)>,
    /// What is pressed into it afterwards: the layer of each form and its border.
    pub forms: Vec<(&'static str, Line)>,
    pub size: Vec2,
    pub cares: Vec<Care>,
}
/// What the cut alone does not make.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Care { /** Pockets, sinks and blind holes, so many. */ Milled(usize), /** Its rim is slanted or round. */ Rim, /** A part of it stands higher than the rest. */ Raised, /** Something is drawn on the other side as well. */ Behind, /** Bent so many times. */ Bent(usize), /** So many forms are pressed into it. */ Formed(usize), /** How far it stretches in a bend was guessed. */ Guessed, /** More hangs on it than the sheet. */ More }
impl Care {
    pub fn say(self) -> Said {
        match self {
            Care::Milled(n) => say!("One pocket or sink is not cut through. It is milled or drilled afterwards|{n} pockets or sinks are not cut through. They are milled or drilled afterwards"),
            Care::Rim => say!("Its edge is slanted or round. The cut is straight, the rest is made afterwards"),
            Care::Raised => say!("A part of it stands higher. The sheet is as thick as that, and the rest is milled down afterwards"),
            Care::Behind => say!("It is written on from both sides. Only the upper side is engraved"),
            Care::Formed(1) => say!("One form is pressed into it afterwards"),
            Care::Formed(n) => say!("{n} forms are pressed into it afterwards"),
            Care::Bent(n) => say!("It is laid flat, and bent once afterwards|It is laid flat, and bent {n} times afterwards"),
            Care::Guessed => say!("How much a bend stretches was guessed (K 0.44). Bend a trial piece first"),
            Care::More => say!("Something on it is not sheet metal, and is not cut"),
        }
    }
}

/// So deep at most is what counts as drawn on it, not milled into it.
pub const SHALLOW: f64 = 0.5;
/// Nobody cuts more than this out of a sheet.
pub const THICKEST: f64 = 50.0;
const TOL: f64 = 0.01;

/// `metal` is what is known of it as a bent sheet.
pub fn cutout(b: &Body, metal: Option<&Metal>) -> Result<Cutout, Fault> {
    if b.sheet { return Err(Fault::new(SKIN)); }
    if let Some(m) = metal { return laid(b, m, false); }
    let t = Metal::guess(b).ok_or_else(|| Fault::new(NOT))?;
    let up = upright(b)?;
    let deep = up.as_ref().map(|u| u.hi - u.lo);
    if deep.is_some_and(|d| d < t + 1e-5) { return level(b, up.as_ref().ok_or_else(|| Fault::new(NOT))?); }
    // it is higher than its faces are apart: either bent, or a plate with something milled into it
    let bent = laid(b, &Metal { t, ..Default::default() }, true);
    match bent { Ok(c) if !c.bends.is_empty() || !c.forms.is_empty() => Ok(c), other => match up { Some(u) => level(b, &u), None => Err(other.err().unwrap_or_else(|| Fault::new(NOT))) } }
}
const NOT: Said = say!("It is not flat, so it cannot be cut out of a sheet");

fn fits(size: Vec2, t: f64) -> Result<(), Fault> {
    if t > THICKEST { return Err(Fault::new(say!("At {} it is too thick to be cut out of a sheet", crate::run::mm(t)))); }
    if t > 0.9 * size.x.min(size.y) { return Err(Fault::new(say!("It is as thick as it is wide: a piece of a bar, not of a sheet"))); }
    Ok(())
}

fn laid(b: &Body, m: &Metal, guessed: bool) -> Result<Cutout, Fault> {
    let q = unfold(b, m, None)?;
    fits(q.size, m.t)?;
    let mut cares = vec![];
    if !q.bends.is_empty() { cares.push(Care::Bent(q.bends.len())); if guessed { cares.push(Care::Guessed); } }
    if !q.forms.is_empty() { cares.push(Care::Formed(q.forms.len())); }
    if q.more { cares.push(Care::More); }
    let forms = q.forms.iter().map(|f| (f.layer(), f.ring.clone())).collect();
    let bends = q.bends.iter().flat_map(|b| b.at.iter().map(|l| (l.0, l.1, b.up))).collect();
    let mut rings = q.rings.into_iter();
    Ok(Cutout { thick: m.t, outer: rings.next().unwrap_or_default(), holes: rings.collect(), marks: vec![], bends, forms, size: q.size, cares })
}

/// Which way is up, how far it goes that way, and all heights at which something begins or ends.
struct Up { n: Vec3, lo: f64, hi: f64, levels: Vec<f64>, straight: bool }
fn odd(e: kern_script::kernel::KernelError) -> Fault { Fault::new(crate::fault::sentence(&e.message)) }
fn upright(b: &Body) -> Result<Option<Up>, Fault> {
    let (all, info) = (lies(b).map_err(odd)?, b.faces().map_err(odd)?);
    // the way in which most of its flat faces look, both sides together
    let mut ways: Vec<(Vec3, f64)> = vec![];
    for (l, f) in all.iter().zip(info) { if let Sits::Plane { n, .. } = l.sits { match ways.iter_mut().find(|w| w.0.cross(n).norm() < 1e-7) { Some(w) => w.1 += f.area, None => ways.push((n, f.area)) } } }
    let Some((n, _)) = ways.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { return Ok(None) };
    let mut h: Vec<f64> = (0..b.parts.edges.len()).flat_map(|e| { let (lo, hi) = trace(b, e).iter().map(|p| p.dot(n)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, v| (a.0.min(v), a.1.max(v))); [lo, hi] }).filter(|v| v.is_finite()).collect();
    h.sort_by(f64::total_cmp);
    h.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
    let (Some(&lo), Some(&hi)) = (h.first(), h.last()) else { return Ok(None) };
    // both ends have to be flat faces
    let ends = |at: f64, s: f64| all.iter().any(|l| matches!(l.sits, Sits::Plane { o, n: m } if m.dot(n) * s > 1.0 - 1e-9 && (o.dot(n) - at).abs() < 1e-5));
    if !ends(hi, 1.0) || !ends(lo, -1.0) || hi - lo < 1e-3 { return Ok(None); }
    let straight = h.len() == 2 && all.iter().all(|l| match l.sits { Sits::Plane { n: m, .. } => m.dot(n).abs() < 1e-7 || m.cross(n).norm() < 1e-7, Sits::Cylinder { axis, .. } => axis.cross(n).norm() < 1e-7, _ => false });
    Ok(Some(Up { n, lo, hi, levels: h, straight }))
}

/// What a cut across it at one height shows.
struct Slice { outer: Line, rim: Vec<Point2>, holes: Vec<(Line, Vec<Point2>)>, area: f64 }
fn slice(rings: Vec<Line>) -> Option<Slice> {
    let mut l: Vec<(Line, Vec<Point2>)> = rings.into_iter().map(|r| { let p = points(&r, TOL); (r, p) }).filter(|r| area(&r.1).abs() > 1e-6).collect();
    l.sort_by(|a, b| area(&b.1).abs().total_cmp(&area(&a.1).abs()));
    let mut l = l.into_iter();
    let (outer, rim) = l.next()?;
    let mut holes: Vec<(Line, Vec<Point2>)> = vec![];
    // what lies in an opening is another piece
    for (r, p) in l { let q = inner(&p); if within(&rim, q) && !holes.iter().any(|h| within(&h.1, q)) { holes.push((r, p)); } }
    let left = area(&rim).abs() - holes.iter().map(|h| area(&h.1).abs()).sum::<f64>();
    Some(Slice { outer, rim, holes, area: left })
}
/// A place inside of a line around something, away from its border.
fn inner(p: &[Point2]) -> Point2 {
    let (lo, hi) = p.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, q| (a.0.min(q.y), a.1.max(q.y)));
    let mut best = (0.0, p[0]);
    for k in 1..8 {
        let y = lo + (hi - lo) * (k as f64 / 8.0 + 0.0137);
        let mut x: Vec<f64> = (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).filter(|(a, b)| (a.y > y) != (b.y > y)).map(|(a, b)| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)).collect();
        x.sort_by(f64::total_cmp);
        for c in x.chunks_exact(2) { if c[1] - c[0] > best.0 { best = (c[1] - c[0], Vec2::new(0.5 * (c[0] + c[1]), y)); } }
    }
    best.1
}
/// Whether all of `p` lies in `q`, or on its border.
fn in_all(p: &[Point2], q: &[Point2]) -> bool { let near = |v: Point2| (0..q.len()).any(|i| crate::metal::apart(q[i], q[(i + 1) % q.len()], v) < 3.0 * TOL); within(q, inner(p)) && p.iter().all(|v| within(q, *v) || near(*v)) }
/// Whether none of it does.
fn out_all(p: &[Point2], q: &[Point2]) -> bool { !within(q, inner(p)) && p.iter().all(|v| !within(q, *v) || (0..q.len()).any(|i| crate::metal::apart(q[i], q[(i + 1) % q.len()], *v) < 3.0 * TOL)) }
fn alike(p: &[Point2], q: &[Point2]) -> bool { (area(p).abs() - area(q).abs()).abs() < 1e-3 * area(p).abs().max(1.0) && in_all(p, q) && in_all(q, p) }

fn level(b: &Body, u: &Up) -> Result<Cutout, Fault> {
    let broken = || Fault::new(say!("The line around it does not close"));
    let t = u.hi - u.lo;
    let mut cares = vec![];
    let (outer, holes, marks);
    if u.straight {
        let here = flat(u.n * u.hi, u.n);
        let s = slice(border(b, &here).ok_or_else(broken)?).ok_or_else(broken)?;
        (outer, holes, marks) = (s.outer, s.holes.into_iter().map(|h| h.0).collect::<Vec<_>>(), vec![]);
    } else {
        // writing belongs on top
        let thin = |a: f64, b: f64| (b - a).abs() < SHALLOW + 1e-6;
        let l = &u.levels;
        let mut h: Vec<(f64, f64)> = l.windows(2).map(|w| (w[0], w[1])).filter(|w| w.1 - w.0 > 1e-4).collect();
        // very many heights: a slanted or round thing says nothing new at each of them
        while h.len() > 12 { let i = (1..h.len() - 1).min_by(|a, b| (h[*a].1 - h[*a].0).total_cmp(&(h[*b].1 - h[*b].0))).unwrap_or(1); let q = h.remove(i); h[i - 1].1 = q.1; }
        let mut cuts: Vec<(f64, f64, Slice)> = vec![];
        let mut walls: Vec<usize> = vec![];
        let here = flat(u.n * u.lo, u.n);
        let at = |z: f64| -> Option<Slice> {
            let f = Frame::new(here.origin() + u.n * (z - u.lo), here.z(), here.x())?;
            let l = Occt.section(&Ctx::new(0, Cancel::default()), b, &f).ok()?;
            slice(l.iter().map(|s| border(s, &here)).collect::<Option<Vec<_>>>()?.into_iter().flatten().collect())
        };
        for &(lo, hi) in &h {
            let mid = at(0.5 * (lo + hi)).ok_or_else(broken)?;
            let e = (1e-3 * (hi - lo)).max(2e-5);
            let (low, high) = (at(lo + e), at(hi - e));
            let same = |a: &Option<Slice>| a.as_ref().is_some_and(|a| (a.area - mid.area).abs() < 1e-4 * mid.area + 1e-3);
            // the same from below to above: straight walls
            if same(&low) && same(&high) { walls.push(cuts.len()); cuts.push((lo, hi, mid)); } else { cuts.extend(low.map(|s| (lo, lo + e, s))); cuts.push((lo + e, hi - e, mid)); cuts.extend(high.map(|s| (hi - e, hi, s))); }
        }
        let full = cuts.iter().max_by(|a, b| area(&a.2.rim).abs().total_cmp(&area(&b.2.rim).abs())).ok_or_else(broken)?;
        let rim = full.2.rim.clone();
        // straight walls that stand further in: something stands on the plate
        let raised = walls.iter().any(|i| !alike(&cuts[*i].2.rim, &rim));
        if raised { cares.push(Care::Raised); }
        if cuts.iter().enumerate().any(|(i, c)| !walls.contains(&i) && !alike(&c.2.rim, &rim)) { cares.push(Care::Rim); }
        let mut through: Vec<(Line, Vec<Point2>)> = vec![];
        let mut blind: Vec<(f64, f64, Line, Vec<Point2>)> = vec![];
        for (i, (lo, hi, s)) in cuts.iter().enumerate() {
            for (r, p) in &s.holes {
                let open = cuts.iter().enumerate().all(|(j, c)| j == i || out_all(p, &c.2.rim) || c.2.holes.iter().any(|q| in_all(p, &q.1)));
                if open { if !through.iter().any(|q| alike(&q.1, p)) { through.push((r.clone(), p.clone())); } }
                else if let Some(q) = blind.iter_mut().find(|q| alike(&q.3, p)) { q.0 = q.0.min(*lo); q.1 = q.1.max(*hi); } else { blind.push((*lo, *hi, r.clone(), p.clone())); }
            }
        }
        // the same opening a little wider further up is one opening
        let kept: Vec<bool> = (0..through.len()).map(|i| !(0..through.len()).any(|j| j != i && in_all(&through[j].1, &through[i].1) && (area(&through[j].1).abs(), j) < (area(&through[i].1).abs(), i))).collect();
        let mut k = kept.iter();
        through.retain(|_| k.next().copied().unwrap_or(true));
        // shallow, and open to one side
        let on = |q: &(f64, f64, Line, Vec<Point2>), top: bool| if top { (q.1 - u.hi).abs() < 1e-3 && thin(q.0, u.hi) } else { (q.0 - u.lo).abs() < 1e-3 && thin(q.1, u.lo) };
        let (above, below) = (blind.iter().filter(|q| on(q, true)).count(), blind.iter().filter(|q| on(q, false)).count());
        let top = above >= below;
        if above > 0 && below > 0 { cares.push(Care::Behind); }
        // a sink around an opening is no writing
        let around = |q: &(f64, f64, Line, Vec<Point2>)| through.iter().any(|h| in_all(&h.1, &q.3));
        let milled = { let mut l: Vec<&Vec<Point2>> = vec![]; for q in &blind { if (on(q, true) || on(q, false)) && !around(q) { continue; } if !l.iter().any(|o| in_all(&q.3, o) || in_all(o, &q.3)) { l.push(&q.3); } } l.len() };
        if milled > 0 { cares.push(Care::Milled(milled)); }
        let volume = b.mass().map_err(odd)?.volume;
        if volume < if raised { 0.75 } else { 0.55 } * t * full.2.area { return Err(Fault::new(say!("Most of it is not as thick as the whole, so it is no flat part"))); }
        let mut m: Vec<Line> = blind.iter().filter(|q| on(q, top) && !around(q)).map(|q| q.2.clone()).collect();
        // seen from above, so the lower side is turned over
        let (mut o, mut hs) = (full.2.outer.clone(), through.into_iter().map(|h| h.0).collect::<Vec<_>>());
        if !top { let f = |p: Point2| Vec2::new(-p.x, p.y); o = turned_over(&o, f); hs = hs.iter().map(|h| turned_over(h, f)).collect(); m = m.iter().map(|h| turned_over(h, f)).collect(); }
        (outer, holes, marks) = (o, hs, m);
    }
    let (outer, mut rest, size) = straightened(outer, [holes, marks]);
    fits(size, t)?;
    let marks = rest.pop().unwrap_or_default();
    Ok(Cutout { thick: t, outer, holes: rest.pop().unwrap_or_default(), marks, bends: vec![], forms: vec![], size, cares })
}
pub(crate) fn turned_over(l: &Line, f: impl Fn(Point2) -> Point2) -> Line { l.iter().map(|b| match b.moved(&f) { Bit::One(Piece::Arc { a, b, c, r, left, full }) => Bit::One(Piece::Arc { a, b, c, r, left: !left, full }), b => b }).collect() }

/// Turned so that the longest straight side lies along x, with its corner in the beginning.
fn straightened(outer: Line, rest: [Vec<Line>; 2]) -> (Line, Vec<Vec<Line>>, Vec2) {
    let to = |p: Point2, d: Vec2| Vec2::new(p.dot(d), d.cross(p));
    let long = outer.iter().filter_map(|b| if let Bit::One(Piece::Line { a, b }) = b { Some(*b - *a) } else { None }).fold(Vec2::new(1e-9, 0.0), |a, b| if b.norm() > a.norm() + 1e-6 { b } else { a }).normalized().unwrap_or(Vec2::new(1.0, 0.0));
    let ends = |d: Vec2| points(&outer, 1e-3).iter().map(|p| to(*p, d)).fold((Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |a, p| (a.0.min(p), a.1.max(p)));
    // wider than high
    let (mut d, mut e) = (long, ends(long));
    if e.1.x - e.0.x < e.1.y - e.0.y - 1e-6 { d = Vec2::new(-long.y, long.x); e = ends(d); }
    if d.x < -1e-9 || d.x.abs() <= 1e-9 && d.y < 0.0 { d = -d; e = ends(d); }
    let f = |p: Point2| to(p, d) - e.0;
    let mv = |l: &Line| -> Line { l.iter().map(|b| b.moved(&f)).collect() };
    (mv(&outer), rest.iter().map(|l| l.iter().map(mv).collect()).collect(), e.1 - e.0)
}

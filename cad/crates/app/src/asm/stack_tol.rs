//! How far a size of a part may be off, and who says so: somebody here, its drawing, its norm, or else the usual for how it is made.
use super::{Form, Which};
use ecad_say::{Said, say};
use app_chain::find::{Shape, Unit};
use app_doc::app_joint::CompId;
use app_doc::assembly::Grip;
use app_doc::names::Edge;
use app_doc::norms::{Group, Make, Norm};
use app_doc::stack::{Stacks, Told};
use app_doc::steps::Pick;
use app_paper::{Along, General, Measure, Part as At, Ref, Sheet, fit as iso286};
use kern_math::{Transform, Vec3};
use std::sync::Arc;

/// What is known about a part of the chain besides its faces.
pub struct Info {
    pub comp: CompId,
    /// How a [`Spot`](app_doc::stack::Spot) calls it.
    pub id: (u32, u32),
    pub which: Which,
    pub name: Said,
    /// The bodies on the stage that belong to it.
    pub bodies: Vec<(usize, Arc<Vec<Form>>, usize)>,
    /// Where each face lies: which of the bodies, and which face of it.
    pub faces: Vec<(usize, usize)>,
    pub norm: Option<Norm>,
    pub long: Option<f64>,
    pub printed: bool,
    pub sheets: Vec<Arc<Sheet>>,
    /** The way down to it in an assembly inside. */ pub path: Vec<u32>,
    pub place: Transform,
}
impl Info {
    pub fn form(&self, f: usize) -> Option<(&Form, usize)> { let (b, i) = *self.faces.get(f)?; let (_, l, k) = self.bodies.get(b)?; Some((l.get(*k)?, i)) }
    /// How a face is called, so that it is found again.
    pub fn grip(&self, f: usize) -> Grip { self.form(f).map_or_else(Grip::default, |(q, i)| Grip { body: Some(q.shown.solid.id), on: q.shown.solid.faces.get(i).map(|f| Pick::Face(*f)), spot: 0, inner: vec![] }) }
    /// The face with that name, the nearest if several have it.
    pub fn find(&self, g: &Grip) -> Option<usize> {
        let Some(Pick::Face(want)) = &g.on else { return None };
        let v = |p: [f64; 3]| Vec3::new(p[0], p[1], p[2]);
        if want.step == 0 { return (0..self.faces.len()).filter_map(|f| { let (q, i) = self.form(f)?; Some((q.shown.seen.mesh.triangles_of(i as u32).map(|t| off(v(want.near), t)).min_by(f64::total_cmp)?, f)) }).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|n| n.0 < 1.0).map(|n| n.1); }
        (0..self.faces.len()).filter_map(|f| { let (q, i) = self.form(f)?; let n = q.shown.solid.faces.get(i)?; (n == want).then(|| (g.body.is_some_and(|b| b != q.shown.solid.id), v(n.near).dist(v(want.near)), f)) }).min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|b| b.2)
    }
    /// The body on the stage and the face of it.
    pub fn on_stage(&self, f: usize) -> Option<(usize, usize)> { let (b, i) = *self.faces.get(f)?; Some((self.bodies.get(b)?.0, i)) }
    fn bought(&self) -> bool { self.norm.as_ref().and_then(Norm::family).is_some_and(|f| f.group != Group::Profiles) }
}

/// How far a place is from a triangle.
fn off(p: Vec3, [a, b, c]: [Vec3; 3]) -> f64 {
    let side = |a: Vec3, b: Vec3| { let d = b - a; let l = d.dot(d); p.dist(if l > 0.0 { a + d * ((p - a).dot(d) / l).clamp(0.0, 1.0) } else { a }) };
    let edge = side(a, b).min(side(b, c)).min(side(c, a));
    let Some(n) = (b - a).cross(c - a).normalized() else { return edge };
    // above the triangle itself it is the height
    if [(a, b), (b, c), (c, a)].iter().all(|(a, b)| (*b - *a).cross(p - *a).dot(n) >= 0.0) { (p - a).dot(n).abs() } else { edge }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From { You, Drawing, Norm, /** Of the title block of its drawing. */ Sheet, /** What is usual. */ Usual }
/// How far a size may be off.
#[derive(Clone, Debug, PartialEq)]
pub struct Tol { pub up: f64, pub lo: f64, pub from: From, pub why: Said, pub fixed: bool, pub dear: f64, pub fit: String }

/// What is asked for.
pub struct Want<'a> { pub unit: usize, /** Of both ends, if the joint or the face has a name. */ pub a: Grip, pub b: Option<Grip>, pub fa: Option<usize>, pub fb: Option<usize>, pub size: f64, pub dir: Vec3, pub aligned: bool, /** What a round face has to do with: the other part and its diameter. */ pub with: Option<(usize, f64)>, pub units: &'a [Unit] }
impl Want<'_> { pub fn aside(&self) -> bool { self.b.is_some() && self.size < 1e-9 } }

pub fn class(s: &Stacks) -> General { s.class.chars().next().and_then(General::from_letter).unwrap_or_default() }
pub fn tolerance(infos: &[Info], s: &Stacks, w: &Want<'_>) -> Tol {
    let i = &infos[w.unit];
    let hole = w.fa.is_some_and(|f| matches!(w.units[w.unit].faces[f].shape, Shape::Round { hollow: true, .. } | Shape::Ball { hollow: true, .. }));
    // a hole is dearer to keep than a shaft, and where things are to each other dearer than both
    let dear = if w.b.is_none() { if hole { 1.25 } else { 1.0 } } else if w.aligned || (w.fa.is_none_or(|f| w.units[w.unit].faces[f].shape != Shape::Flat) && w.fb.is_none_or(|f| w.units[w.unit].faces[f].shape != Shape::Flat)) { 1.2 } else { 1.0 };
    let tol = |up: f64, lo: f64, from: From, why: Said| Tol { up, lo, from, why, fixed: i.bought() && from != From::You, dear, fit: String::new() };
    if let Some(t) = s.told((i.which.0, i.which.1), &w.a, w.b.as_ref(), w.aside()) { return Tol { fit: t.fit.clone(), ..tol(t.up, t.lo, From::You, if t.fit.is_empty() { say!("Typed here") } else { say!("{}, typed here", t.fit) }) }; }
    if let Some((up, lo, fit)) = drawing(i, w) { return Tol { fit: fit.clone(), ..tol(up, lo, From::Drawing, if fit.is_empty() { say!("On its drawing") } else { say!("{fit}, on its drawing") }) }; }
    let fitted = |code: &str, d: f64| iso286(code, d).ok().map(|l| (l.up, l.lo));
    if let Some((up, lo, why)) = norm(i, w) { return tol(up, lo, From::Norm, why); }
    let sheet = i.sheets.first().map(|s| s.general);
    let g = sheet.unwrap_or_else(|| class(s));
    let general = |d: f64| g.length(d.max(3.0)).unwrap_or(4.0 * (d / 2000.0).max(1.0));
    let (from, says) = if sheet.is_some() { (From::Sheet, say!("ISO 2768-{}, as its drawing says", g.letter())) } else { (From::Usual, say!("ISO 2768-{}, as usual", g.letter())) };
    // a round face that something sits in or on is made to fit it
    if w.b.is_none() && let Some((u, d)) = w.with {
        let (h, p) = if hole { (w.size, d) } else { (d, w.size) };
        let other = &infos[u];
        if let Some(n) = &other.norm && let Some(f) = n.family() {
            let code = match f.group { Group::Bearings => Some(if hole { ("H7", say!("H7, usual for a seat for a bearing")) } else { ("h6", say!("h6, usual for a seat for a bearing")) }), Group::Pins if hole => Some(("H7", say!("H7, usual for a hole for a dowel pin"))), Group::Screws if hole && h > p + 0.05 => Some(("H13", say!("H13, usual for a hole for a screw"))), _ => None };
            if let Some((c, what)) = code && let Some((up, lo)) = fitted(c, w.size) { return Tol { fit: c.into(), ..tol(up, lo, From::Usual, what) }; }
        }
        // so close together that both can only be meant as a fit
        let loose = if i.printed { 0.1 } else { general(w.size) };
        if h - p < 2.0 * loose && h - p > -0.02 && !i.printed && !other.printed {
            let c = if hole { "H7" } else if h - p < 0.005 { "g6" } else { "h6" };
            if let Some((up, lo)) = fitted(c, w.size) { return Tol { fit: c.into(), ..tol(up, lo, From::Usual, say!("{c}, as it runs in the other")) }; }
        }
    }
    if i.printed { let t = if w.b.is_none() { 0.1f64 } else { 0.2 }.max(0.005 * w.size); let t = (t * 100.0).round() / 100.0; return tol(t, -t, From::Usual, say!("As well as a printer does it")); }
    if w.aligned { let t = match g { General::Fine => 0.05, General::Medium => 0.1, _ => 0.25 }; return tol(t, -t, from, say!("Runs true, {}", match g { General::Fine => "ISO 2768-H", General::Medium => "ISO 2768-K", _ => "ISO 2768-L" })); }
    let t = general(w.size);
    tol(t, -t, from, says)
}

/// What a norm says about a bought part, in mm.
fn norm(i: &Info, w: &Want<'_>) -> Option<(f64, f64, Said)> {
    let n = i.norm.as_ref()?;
    let f = n.family()?;
    let m = n.make()?;
    let called = if f.norm.is_empty() { f.name } else { f.norm };
    let is = |v: f64| (w.size - v).abs() < 2e-3 * v.max(1.0);
    let fit = |c: &str| iso286(c, w.size.max(1.0)).ok().map(|l| (l.up, l.lo));
    let bought = |(up, lo): (f64, f64)| Some((up, lo, say!("As bought, {called}")));
    let step = |l: &[(f64, f64)], d: f64| l.iter().find(|q| d <= q.0).map(|q| q.1);
    let round = w.b.is_none();
    if w.aligned { return match f.group { Group::Bearings => bought((0.005, -0.005)), Group::Pins => bought((0.0, 0.0)), Group::Profiles => None, _ => bought((0.1, -0.1)) }; }
    match m {
        // ISO 492, class Normal
        Make::Ball { d, w: wide, b } => {
            if round && is(d) { return bought((0.0, -step(&[(18.0, 0.008), (30.0, 0.010), (50.0, 0.012), (80.0, 0.015), (120.0, 0.020), (180.0, 0.025)], d)?)); }
            if round { return bought((0.0, -step(&[(18.0, 0.008), (30.0, 0.009), (50.0, 0.011), (80.0, 0.013), (120.0, 0.015), (150.0, 0.018), (180.0, 0.025), (250.0, 0.030)], w.size)?)); }
            if is(b) || is(wide) { return bought((0.0, -step(&[(2.5, 0.040), (50.0, 0.120), (80.0, 0.150), (120.0, 0.200), (180.0, 0.250)], d)?)); }
            None
        }
        Make::Ring { h, .. } if !round && is(h) => bought((0.0, -step(&[(0.7, 0.05), (1.75, 0.06), (2.5, 0.07), (3.0, 0.08), (4.0, 0.10)], h)?)),
        Make::Washer { h, .. } if !round && is(h) => { let t = step(&[(0.5, 0.05), (1.0, 0.1), (2.0, 0.2), (3.0, 0.3), (4.0, 0.3), (5.0, 0.6)], h)?; bought((t, -t)) }
        Make::Washer { .. } if round => bought(fit("H13")?),
        Make::Pin { .. } if round => bought(fit("m6")?),
        Make::Pin { .. } => { let t = step(&[(10.0, 0.25), (50.0, 0.5), (f64::INFINITY, 0.75)], w.size)?; bought((t, -t)) }
        Make::Key { b, h } if !round => if is(b) { bought(fit("h9")?) } else if is(h) { bought(fit(if h > 6.0 { "h11" } else { "h9" })?) } else { bought((0.0, -step(&[(28.0, 0.2), (80.0, 0.3), (f64::INFINITY, 0.5)], w.size)?)) },
        Make::Nut { h, .. } | Make::Lock { h, .. } if !round && is(h) => bought(fit("h14")?),
        _ if f.group == Group::Screws => {
            // the thread itself, 6g: how far below its size it begins, and how wide it is
            if round { return bought(match [(3.0, 0.020, 0.106), (4.0, 0.022, 0.140), (5.0, 0.024, 0.150), (6.0, 0.026, 0.180), (8.0, 0.028, 0.212), (10.0, 0.032, 0.236), (12.0, 0.034, 0.265), (16.0, 0.038, 0.280), (20.0, 0.042, 0.335), (24.0, 0.048, 0.375), (30.0, 0.053, 0.425)].iter().find(|q| w.size <= q.0 + 1e-6) { Some((_, e, t)) => (-e, -e - t), None => fit("h13")? }); }
            if is_head(&m, w.size) { return bought(fit(if w.size > 5.0 { "h14" } else { "h13" })?); }
            bought(fit("js15")?)
        }
        _ => None,
    }
}
fn is_head(m: &Make, v: f64) -> bool { if let Make::Cap { q, .. } = m { (q.d - v).abs() < 1e-3 } else { false } }

/// What its drawing says about this size.
fn drawing(i: &Info, w: &Want<'_>) -> Option<(f64, f64, String)> {
    let fa = w.fa?;
    let here = |s: &Sheet, view| s.look(view);
    for s in &i.sheets {
        for q in &s.sizes {
            let Ok(Some((up, lo))) = q.tolerance.limits(w.size) else { continue };
            let hit = match &q.what {
                Measure::Diameter { of } | Measure::Hole { of } => w.b.is_none() && lies(i, of, fa),
                // half of it is off by half as much
                Measure::Radius { of } => w.b.is_none() && lies(i, of, fa),
                Measure::Distance { a, b, along } | Measure::Coordinate { of: a, zero: b, along } => w.fb.is_some_and(|fb| (lies(i, a, fa) && lies(i, b, fb)) || (lies(i, a, fb) && lies(i, b, fa))) && !w.aligned && {
                    let u = i.place.inverse().direction(w.dir);
                    let flat = |f: usize| w.units[w.unit].faces[f].shape == Shape::Flat;
                    let whole = matches!(a.part, At::Face | At::Edge) && matches!(b.part, At::Face | At::Edge);
                    match (along, here(s, q.view)) {
                        // between faces there is only one distance
                        _ if whole && (flat(fa) || w.fb.is_some_and(flat)) => true,
                        (Along::Straight, _) => { let d = b.near - a.near; w.size > 1e-9 && ((d.norm() - w.size).abs() < 1e-3 || whole) }
                        (Along::Across, Some(l)) => l.right.dot(u).abs() > 1.0 - 1e-6,
                        (Along::Up, Some(l)) => l.up.dot(u).abs() > 1.0 - 1e-6,
                        _ => false,
                    }
                },
                _ => false,
            };
            if !hit { continue; }
            let two = if matches!(q.what, Measure::Radius { .. }) { 2.0 } else { 1.0 };
            return Some((up * two, lo * two, if let app_paper::Tolerance::Fit { code, .. } = &q.tolerance { code.clone() } else { String::new() }));
        }
    }
    None
}
/// Whether something a size was taken from belongs to a face: the face itself, or an edge of it.
fn lies(i: &Info, r: &Ref, f: usize) -> bool {
    let Some((q, k)) = i.form(f) else { return false };
    let s = &q.shown.solid;
    if s.id.number() != r.body { return false; }
    match r.part {
        At::Face | At::Rim => {
            // several pieces of a wall have one name: the one that is meant is the nearest
            let v = |p: [f64; 3]| Vec3::new(p[0], p[1], p[2]);
            s.faces.iter().enumerate().filter(|n| n.1.number() == r.id).min_by(|a, b| v(a.1.near).dist(r.near).total_cmp(&v(b.1.near).dist(r.near))).is_some_and(|n| n.0 == k)
        }
        At::Place => false,
        _ => s.body.edges().is_ok_and(|l| l.iter().any(|e| e.faces.contains(&k) && matches!(e.faces.map(|f| s.faces.get(f)), [Some(a), Some(b)] if Edge::new(*a, *b, [0.0; 3]).number() == r.id))),
    }
}
/// The size that somebody tells, as it is kept.
pub fn told(of: Which, a: &Grip, b: Option<&Grip>, aside: bool, up: f64, lo: f64, fit: &str) -> Told { Told { of: (of.0, of.1), a: a.clone(), b: b.cloned(), aside, up, lo, fit: fit.into() } }

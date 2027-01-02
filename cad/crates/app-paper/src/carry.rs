//! Sizes that travel without the paper: what is said about which faces of which body. A file such as STEP can hold them, and they come back
//! onto a sheet from there.

use crate::features::SAME;
use crate::refs::{Found, Part, Ref};
use crate::sheet::{Sheet, SizeId};
use crate::size::{Along, Form, Measure, Size, Tolerance};
use crate::solid::Sits;
use crate::solids::Solids;
use crate::told::hole_of;
use kern_math::Vec3;

/// Which body, by its place in the list, and which of its faces.
pub type Face = (usize, usize);

/// What is said.
#[derive(Clone, Debug, PartialEq)]
pub enum Is {
    Diameter,
    Radius,
    /// Between `a` and `b`.
    Distance,
    /// In degrees, between `a` and `b`, or of a cone.
    Angle,
    /// A tolerance of form or place.
    Frame { form: Form, /** The zone is round. */ round: bool, /** Ⓜ */ most: bool, to: Vec<char> },
    /// A face others are measured from.
    Datum(char),
}

/// One size, one frame or one datum.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub is: Is,
    /// In mm or degrees: the size, or the width of the zone. None if nobody says it.
    pub value: Option<f64>,
    pub tolerance: Tolerance,
    pub a: Vec<Face>,
    pub b: Vec<Face>,
}

/// What became of sizes that came onto a sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken { /** On a sheet now. */ pub there: usize, /** No view shows what they are about. */ pub left: usize, /** The shape has another size than the one that is said. */ pub other: usize }

/// How far two faces are apart, the shortest way: flat ones that are parallel, and the axes of round ones.
fn apart(all: &Solids, a: Face, b: Face) -> Option<f64> {
    enum At { Flat(Vec3, Vec3), Axis(Vec3, Vec3) }
    let of = |(b, f): Face| match all.all.get(b)?.faces.get(f)?.sits { Sits::Plane { o, n } => Some(At::Flat(o, n)), Sits::Sphere { o, .. } => Some(At::Axis(o, Vec3::ZERO)), s => s.axis().map(|(o, d)| At::Axis(o, d)) };
    match (of(a)?, of(b)?) {
        (At::Flat(o, n), At::Flat(p, m)) => (n.cross(m).norm() < 1e-6).then(|| (p - o).dot(n).abs()),
        (At::Flat(o, n), At::Axis(p, d)) | (At::Axis(p, d), At::Flat(o, n)) => (n.dot(d).abs() < 1e-6).then(|| (p - o).dot(n).abs()),
        (At::Axis(o, d), At::Axis(p, e)) => { let l = if d == Vec3::ZERO { e } else { d }; (d.cross(e).norm() < 1e-6).then(|| (p - o - l * (p - o).dot(l)).norm()) }
    }
}
/// The angle between two flat faces, in degrees: that between their lines on the paper, or what is left to 180.
fn leaning(all: &Solids, a: Face, b: Face, v: f64) -> bool {
    let n = |(b, f): Face| match all.all.get(b)?.faces.get(f)?.sits { Sits::Plane { n, .. } => Some(n), _ => None };
    let (Some(n), Some(m)) = (n(a), n(b)) else { return false };
    let d = n.dot(m).clamp(-1.0, 1.0).acos().to_degrees();
    [d, 180.0 - d, 360.0 - d, 180.0 + d].iter().any(|x| (x - v).abs() < 1e-3)
}

impl Solids {
    /// All faces that lie on the same round surface.
    fn whole(&self, (b, f): Face) -> Vec<Face> { self.wall(b, f).map_or_else(|| vec![(b, f)], |w| w.faces.iter().map(|f| (b, *f as usize)).collect()) }
    /// The faces that somebody may have meant who took a size from this line or corner. Files know sizes of faces only.
    fn meant(&self, r: &Ref) -> Vec<Face> {
        let two = |b: usize, e: usize| self.all[b].edges[e].faces.iter().filter(|f| **f != crate::known::NONE).map(|f| (b, *f as usize)).collect::<Vec<_>>();
        match self.find(r) {
            Some(Found::Face(b, f)) => vec![(b, f)],
            Some(Found::Edge(b, e)) => two(b, e),
            Some(Found::Point(p)) if r.part != Part::Place => {
                let mut l = vec![];
                for (b, s) in self.all.iter().enumerate().filter(|s| s.1.id == r.body) {
                    for (e, k) in s.edges.iter().enumerate() { if (k.mid - p).norm() < SAME || !k.space.is_closed() && [0.0, 1.0].iter().any(|t| (k.space.at(*t) - p).norm() < SAME) { for f in two(b, e) { if !l.contains(&f) { l.push(f); } } } }
                }
                l
            }
            _ => vec![],
        }
    }
    /// The round face behind a circle or a round face.
    fn turned(&self, r: &Ref, rad: Option<f64>) -> Option<Face> { self.meant(r).into_iter().find(|(b, f)| self.round(Found::Face(*b, *f)).is_some_and(|(_, _, x)| rad.is_none_or(|r| (x - r).abs() < SAME))) }
}

/// What a size says about faces. None if a file has no word for it.
fn told(all: &Solids, q: &Size, value: f64) -> Option<Told> {
    let say = |is: Is, a: Vec<Face>, b: Vec<Face>| Some(Told { is, value: Some(value), tolerance: q.tolerance.clone(), a, b });
    let pair = |a: Vec<Face>, b: Vec<Face>, fits: &dyn Fn(Face, Face) -> bool| a.iter().find_map(|x| b.iter().find(|y| x != *y && fits(*x, **y)).map(|y| (*x, *y)));
    let far = |a: &Ref, b: &Ref, v: f64| {
        // an edge by itself has its length from the face at one end to that at the other
        let (l, m) = if a == b && let Some(Found::Edge(k, e)) = all.find(a) {
            let end = |t: f64| all.meant(&Ref::end(a.body, all.all[k].edges[e].id, all.all[k].edges[e].space.at(t)));
            (end(0.0), end(1.0))
        } else { (all.meant(a), all.meant(b)) };
        pair(l, m, &|x, y| apart(all, x, y).is_some_and(|d| d > SAME && (d - v).abs() < SAME))
    };
    match &q.what {
        Measure::Distance { a, b, .. } => { let (x, y) = far(a, b, value)?; say(Is::Distance, all.whole(x), all.whole(y)) }
        Measure::Coordinate { of, zero, .. } => { let (x, y) = far(zero, of, value.abs())?; Some(Told { is: Is::Distance, value: Some(value.abs()), tolerance: q.tolerance.clone(), a: all.whole(x), b: all.whole(y) }) }
        Measure::Diameter { of } => say(Is::Diameter, all.whole(all.turned(of, Some(0.5 * value))?), vec![]),
        Measure::Radius { of } => say(Is::Radius, all.whole(all.turned(of, Some(value))?), vec![]),
        Measure::Angle { a, b } => { let (x, y) = pair(all.meant(a), all.meant(b), &|x, y| leaning(all, x, y, value))?; say(Is::Angle, vec![x], vec![y]) }
        Measure::Hole { of } => {
            let (b, i) = hole_of(all, all.find(of)?)?;
            let f = all.features(b);
            // the narrowest one gives the hole its name, and equal holes are one thing
            let l: Vec<Face> = (0..f.holes.len()).filter(|j| *j == i || q.all && f.alike(i, *j)).filter_map(|j| f.core(&f.holes[j])).flat_map(|s| f.walls[s.wall].faces.iter().map(|k| (b, *k as usize))).collect();
            if l.is_empty() { None } else { say(Is::Diameter, l, vec![]) }
        }
        Measure::Frame { of, form, value, round, most, to } => { let on = all.meant(of); let one = all.turned(of, None).or(on.first().copied())?; Some(Told { is: Is::Frame { form: *form, round: *round, most: *most, to: to.clone() }, value: Some(*value), tolerance: Tolerance::None, a: all.whole(one), b: vec![] }) }
        Measure::Datum { of, letter } => { let on = all.meant(of); let one = all.turned(of, None).or(on.first().copied())?; Some(Told { is: Is::Datum(*letter), value: None, tolerance: Tolerance::None, a: all.whole(one), b: vec![] }) }
        _ => None,
    }
}

/// How often the same thing is said: the same faces, whichever comes first.
fn same(p: &Told, q: &Told) -> bool {
    let meet = |a: &[Face], b: &[Face]| a.iter().any(|f| b.contains(f));
    let kind = match (&p.is, &q.is) { (Is::Frame { form: a, .. }, Is::Frame { form: b, .. }) => a == b, (a, b) => a == b };
    kind && (meet(&p.a, &q.a) && (p.b.is_empty() && q.b.is_empty() || meet(&p.b, &q.b)) || !p.b.is_empty() && meet(&p.a, &q.b) && meet(&p.b, &q.a))
}

/// What all sheets say, each thing once, and how many sizes have no word in a file: notes, chamfers and the like.
pub fn carried(sheets: &[&Sheet], all: &Solids) -> (Vec<Told>, usize) {
    let (mut out, mut left): (Vec<Told>, usize) = (vec![], 0);
    for s in sheets {
        let seen = s.draw(all).sizes;
        for q in &s.sizes {
            let v = seen.iter().find(|m| m.size == q.id).map(|m| m.value);
            match v.and_then(|v| told(all, q, v)) {
                Some(t) => match out.iter_mut().find(|o| same(o, &t)) { Some(o) => if o.tolerance == Tolerance::None { o.tolerance = t.tolerance; }, None => out.push(t) },
                None => left += 1,
            }
        }
    }
    (out, left)
}

/// Puts what a file says onto the sheets: where a size is there already it gets its tolerance, else it comes into the first view that shows it.
pub fn take(sheets: &mut [Sheet], all: &Solids, l: &[Told]) -> Taken {
    let mut done = Taken::default();
    let mut known: Vec<(usize, SizeId, Told)> = vec![];
    for (i, s) in sheets.iter().enumerate() { let seen = s.draw(all).sizes; for q in &s.sizes { if let Some(m) = seen.iter().find(|m| m.size == q.id) && let Some(t) = told(all, q, m.value) { known.push((i, q.id, t)); } } }
    for t in l {
        if let Some((i, id, _)) = known.iter().find(|k| same(&k.2, t)) && let Some(q) = sheets[*i].get_mut(*id) {
            if t.tolerance != Tolerance::None { q.tolerance = t.tolerance.clone(); }
            done.there += 1;
            continue;
        }
        let refs = |f: &[Face]| f.iter().filter_map(|(b, f)| all.face_ref(*b, *f)).collect::<Vec<_>>();
        let (a, b) = (refs(&t.a), refs(&t.b));
        let Some(first) = a.first().copied() else { done.left += 1; continue };
        let hole = t.a.first().and_then(|(b, f)| hole_of(all, Found::Face(*b, *f))).is_some();
        let mut ways: Vec<Measure> = match &t.is {
            Is::Diameter => { let l = a.iter().take(8).map(|of| Measure::Diameter { of: *of }); if hole { std::iter::once(Measure::Hole { of: first }).chain(l).collect() } else { l.collect() } }
            Is::Radius => a.iter().take(8).map(|of| Measure::Radius { of: *of }).collect(),
            Is::Distance => vec![],
            Is::Angle => a.iter().take(8).flat_map(|a| b.iter().take(8).map(|b| Measure::Angle { a: *a, b: *b })).collect(),
            Is::Frame { form, round, most, to } => a.iter().take(8).map(|of| Measure::Frame { of: *of, form: *form, value: t.value.unwrap_or(0.0), round: *round, most: *most, to: to.clone() }).collect(),
            Is::Datum(c) => a.iter().take(8).map(|of| Measure::Datum { of: *of, letter: *c }).collect(),
        };
        if t.is == Is::Distance {
            // of several faces, the two that are as far apart as is said come first
            let mut pairs: Vec<(Face, Face)> = t.a.iter().take(8).flat_map(|x| t.b.iter().take(8).map(|y| (*x, *y))).collect();
            let off = |p: &(Face, Face)| apart(all, p.0, p.1).zip(t.value).map_or(f64::MAX, |(d, v)| (d - v).abs());
            pairs.sort_by(|p, q| off(p).total_cmp(&off(q)));
            for (x, y) in pairs { if let (Some(x), Some(y)) = (all.face_ref(x.0, x.1), all.face_ref(y.0, y.1)) { ways.extend([Along::Straight, Along::Across, Along::Up].map(|along| Measure::Distance { a: x, b: y, along })); } }
        }
        let place = ways.iter().find_map(|m| sheets.iter().enumerate().find_map(|(i, s)| s.views.iter().find(|v| s.can(all, v.id, m)).map(|v| (i, v.id, m.clone()))));
        let Some((i, view, m)) = place else { done.left += 1; continue };
        let s = &mut sheets[i];
        let id = s.measure(view, m);
        if let Some(q) = s.get_mut(id) { q.tolerance = t.tolerance.clone(); if matches!(q.what, Measure::Hole { .. }) { q.all = t.a.len() > 1; } }
        done.there += 1;
        // what is said of the size and what the shape has are two things
        if !matches!(t.is, Is::Frame { .. } | Is::Datum(_)) && let (Some(v), Some(m)) = (t.value, s.draw(all).sizes.iter().find(|m| m.size == id)) && (m.value.abs() - v).abs() > 1e-3 * v.abs().max(1.0) { done.other += 1; }
    }
    for s in sheets { s.arrange(all, crate::draw::Arrange::New); }
    done
}

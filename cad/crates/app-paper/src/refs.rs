//! What sizes hold on to: faces, edges and points of the bodies. They are found again by their numbers after a body has changed, and
//! where a number fits more than one thing, the nearest to where it was last seen wins.

use ecad_say::{Said, say};
use crate::known::{Line, Skin, Solid};
use crate::once::Of;
use crate::solid::{Curve, Sits};
use crate::solids::Solids;
use crate::space::Look;
use crate::trace::Rect;
use kern_math::{Vec2, Vec3};

/// Which part of a body is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Face,
    Edge,
    /// The end of an edge that is nearest.
    End,
    /// The middle of an edge, or of its circle.
    Middle,
    /// Where a round face reaches furthest, away from the other end of the size.
    Rim,
    /// A place in space that belongs to nothing.
    Place,
}

/// Something of a body, by the number the app has for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ref {
    pub part: Part,
    /// The numbers of the body and of its face or edge.
    pub body: u64,
    pub id: u64,
    /// Where it was last seen.
    pub near: Vec3,
}

impl Ref {
    pub fn face(body: u64, id: u64, near: Vec3) -> Self { Self { part: Part::Face, body, id, near } }
    pub fn edge(body: u64, id: u64, near: Vec3) -> Self { Self { part: Part::Edge, body, id, near } }
    pub fn rim(body: u64, face: u64, near: Vec3) -> Self { Self { part: Part::Rim, body, id: face, near } }
    pub fn end(body: u64, edge: u64, near: Vec3) -> Self { Self { part: Part::End, body, id: edge, near } }
    pub fn place(near: Vec3) -> Self { Self { part: Part::Place, body: 0, id: 0, near } }
}

/// The thing itself, by its place in the lists.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Found { Face(usize, usize), Edge(usize, usize), Point(Vec3) }

/// How something shows in a view, in the millimetres of the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Spot {
    Point(Vec2),
    /// A circle, or a round face seen along its axis.
    Round { c: Vec2, r: f64 },
    /// A straight edge, a flat face or a circle seen from the side.
    Line { a: Vec2, b: Vec2 },
    /// The axis of a round face seen from the side.
    Axis { a: Vec2, b: Vec2, r: f64 },
}

pub(crate) const GONE: Said = say!("What it was taken from is gone.");

impl Solids {
    pub(crate) fn find(&self, r: &Ref) -> Option<Found> {
        if r.part == Part::Place { return r.near.is_finite().then_some(Found::Point(r.near)); }
        let far = |p: Vec3| p.dist(r.near);
        let best = |list: Vec<(f64, Found)>| list.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
        let bodies = || self.all.iter().enumerate().filter(|(_, s)| s.id == r.body);
        match r.part {
            Part::Face | Part::Rim => best(bodies().flat_map(|(b, s)| s.faces.iter().enumerate().filter(|(_, f)| f.id == r.id && !f.tris.is_empty()).map(move |(i, f)| (far(f.mid), Found::Face(b, i)))).collect()),
            _ => {
                let edges = bodies().flat_map(|(b, s)| s.edges.iter().enumerate().filter(|(_, e)| e.id == r.id && !e.bounds.is_empty()).map(move |(i, e)| (b, i, e)));
                best(match r.part {
                    Part::Edge => edges.map(|(b, i, e)| (far(e.mid), Found::Edge(b, i))).collect(),
                    Part::Middle => edges.map(|(_, _, e)| (far(e.mid), Found::Point(e.mid))).collect(),
                    _ => edges.flat_map(|(_, _, e)| [0.0, 1.0].map(|t| { let p = e.space.at(t); (far(p), Found::Point(p)) })).collect(),
                })
            }
        }
    }
    /// Whether a size can still be taken from it.
    pub fn has(&self, r: &Ref) -> bool { self.find(r).is_some() }
    /// Looks where it is now and remembers that place. Tells whether it is still there.
    pub fn follow(&self, r: &mut Ref) -> bool {
        match self.find(r) {
            Some(Found::Face(b, f)) => r.near = self.all[b].faces[f].mid,
            Some(Found::Edge(b, e)) => r.near = self.all[b].edges[e].mid,
            Some(Found::Point(p)) => r.near = p,
            None => return false,
        }
        true
    }
    /// A face by its place in the lists, as something to take a size from.
    pub fn face_ref(&self, body: usize, face: usize) -> Option<Ref> { let s = self.all.get(body)?; let f = s.faces.get(face)?; Some(Ref::face(s.id, f.id, f.mid)) }
    pub fn edge_ref(&self, body: usize, edge: usize) -> Option<Ref> { let s = self.all.get(body)?; let e = s.edges.get(edge)?; Some(Ref::edge(s.id, e.id, e.mid)) }
    /// What a line of a view shows. Close to one end of an edge, within `reach` millimetres of the part, it is that corner.
    pub fn line_ref(&self, look: &Look, of: Of, at: Vec2, reach: f64) -> Option<Ref> {
        match of {
            Of::Edge { body, edge } => {
                let e = self.all.get(body as usize)?.edges.get(edge as usize)?;
                let end = [0.0, 1.0].map(|t| e.space.at(t)).into_iter().filter(|p| !e.space.is_closed() && look.at(*p).dist(at) <= reach).min_by(|a, b| look.at(*a).dist(at).total_cmp(&look.at(*b).dist(at)));
                match end { Some(p) => Some(Ref::end(self.all[body as usize].id, e.id, p)), None => self.edge_ref(body as usize, edge as usize) }
            }
            Of::Outline { body, face } | Of::Cut { body, face } => self.face_ref(body as usize, face as usize),
        }
    }

    /// What a round thing is: its middle, its axis and its radius.
    pub(crate) fn round(&self, f: Found) -> Option<(Vec3, Vec3, f64)> {
        match f {
            Found::Face(b, f) => match self.all[b].faces[f].sits {
                Sits::Cylinder { axis, r, .. } => { let w = self.wall(b, f)?; Some((w.mid(), axis, r)) }
                Sits::Sphere { o, r } => Some((o, Vec3::ZERO, r)),
                Sits::Torus { o, axis, minor, .. } => Some((o, axis, minor)),
                _ => None,
            },
            Found::Edge(b, e) => match self.all[b].edges[e].curve { Curve::Circle { o, axis, r } => Some((o, axis, r)), _ => None },
            Found::Point(_) => None,
        }
    }
    /// The middle of something: of the axis of a round face, of the area of any other.
    pub(crate) fn middle(&self, f: Found) -> Vec3 {
        match f { Found::Point(p) => p, Found::Edge(b, e) => self.all[b].edges[e].mid, Found::Face(b, i) => match self.wall(b, i) { Some(w) => w.mid(), None => self.all[b].faces[i].mid } }
    }
    pub(crate) fn wall(&self, b: usize, f: usize) -> Option<&crate::features::Wall> { let k = self.features(b); k.walls.get(*k.of.get(f)? as usize) }

    /// How it shows in a view. The error says in words why it can not be used there.
    pub(crate) fn spot(&self, l: &Look, r: &Ref) -> Result<Spot, Said> { self.spot_of(l, self.find(r).ok_or(GONE)?) }
    pub(crate) fn spot_of(&self, l: &Look, f: Found) -> Result<Spot, Said> {
        let along = |d: Vec3| d.cross(l.to).norm() < 1e-6;
        let across = |d: Vec3| d.dot(l.to).abs() < 1e-6;
        let askew = || Err(say!("It is seen at an angle here, so that it has no true size in this view."));
        match f {
            Found::Point(p) => Ok(Spot::Point(l.at(p))),
            Found::Face(b, i) => {
                let (s, f): (&Solid, &Skin) = (&self.all[b], &self.all[b].faces[i]);
                match f.sits {
                    Sits::Plane { o, n } => {
                        if along(n) { return Err(say!("This face is seen from the front here. Its place shows in a view from the side.")); }
                        if !across(n) { return askew(); }
                        let (m, p) = (Vec2::new(n.dot(l.right), n.dot(l.up)), l.at(o));
                        let d = m.perp();
                        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                        for t in &s.tri[f.tris.clone()] { for k in t.p { let x = l.at(s.at[k as usize]).dot(d); (lo, hi) = (lo.min(x), hi.max(x)); } }
                        let q = |x: f64| m * p.dot(m) + d * x;
                        Ok(Spot::Line { a: q(lo), b: q(hi) })
                    }
                    Sits::Sphere { o, r } => Ok(Spot::Round { c: l.at(o), r }),
                    Sits::Other => Err(say!("This face has no simple shape a size could be taken from.")),
                    sits => {
                        let Some(w) = self.wall(b, i) else { return askew() };
                        if along(w.axis) { return Ok(Spot::Round { c: l.at(w.o), r: match sits { Sits::Cylinder { r, .. } => r, Sits::Torus { major, minor, .. } => major + minor, _ => w.r(w.lo).max(w.r(w.hi)) } }); }
                        if !across(w.axis) { return askew(); }
                        Ok(Spot::Axis { a: l.at(w.at(w.lo)), b: l.at(w.at(w.hi)), r: match sits { Sits::Cylinder { r, .. } => r, Sits::Torus { major, minor, .. } if !w.inner => major + minor, _ => w.r(w.lo).max(w.r(w.hi)) } })
                    }
                }
            }
            Found::Edge(b, i) => {
                let e: &Line = &self.all[b].edges[i];
                let (a, z) = (l.at(e.space.at(0.0)), l.at(e.space.at(1.0)));
                match e.curve {
                    Curve::Line => { let d = (e.space.at(1.0) - e.space.at(0.0)).normalized().unwrap_or(Vec3::X); if along(d) { Ok(Spot::Point(a)) } else if across(d) { Ok(Spot::Line { a, b: z }) } else { askew() } }
                    Curve::Circle { o, axis, r } => {
                        if along(axis) { return Ok(Spot::Round { c: l.at(o), r }); }
                        if !across(axis) { return askew(); }
                        let box2 = Rect::of((0..=32).map(|k| l.at(e.space.at(f64::from(k) / 32.0))));
                        let d = Vec2::new(axis.dot(l.right), axis.dot(l.up)).perp();
                        let c = l.at(o);
                        if e.space.is_closed() { return Ok(Spot::Line { a: c - d * r, b: c + d * r }); }
                        let x = [box2.min, box2.max, Vec2::new(box2.min.x, box2.max.y), Vec2::new(box2.max.x, box2.min.y)].map(|p| (p - c).dot(d));
                        Ok(Spot::Line { a: c + d * x.iter().copied().fold(f64::INFINITY, f64::min), b: c + d * x.iter().copied().fold(f64::NEG_INFINITY, f64::max) })
                    }
                    _ => Err(say!("This edge has no simple shape a size could be taken from.")),
                }
            }
        }
    }
}

//! Finds again what a step works on: flat places, axes, faces and edges, by their names.
use ecad_say::say;
use crate::fault::{Do, Fault, Mend, no};
use crate::Solid;
use crate::run::Run;
use app_doc::names::{Edge, Face, Pos};
use app_doc::steps::{Axis, On, Pick};
use kern_math::{Frame, Vec3};
use kern_occt::show::{Sits, lies};
use kern_script::kernel::{Bend, EdgeKind};
use std::collections::{BTreeMap, BTreeSet};

pub fn vec(p: Pos) -> Vec3 { Vec3::new(p[0], p[1], p[2]) }
pub fn pos(p: Vec3) -> Pos { [p.x, p.y, p.z] }

/// A direction without the last bits of rounding.
fn clean(n: Vec3) -> Vec3 {
    let c = |v: f64| if v.abs() < 1e-12 { 0.0 } else if (v.abs() - 1.0).abs() < 1e-12 { v.signum() } else { v };
    Vec3::new(c(n.x), c(n.y), c(n.z))
}

/// The way a flat place is drawn on: X to the right, up is up. Its middle is the one of the space, moved straight onto it,
/// so that a drawing stays where it is when the place moves in or out.
pub fn flat(o: Vec3, n: Vec3) -> Frame {
    let n = clean(n);
    let x = if n.x == 0.0 && n.y == 0.0 { Vec3::X } else { clean((Vec3::Z - n * n.z).normalized().unwrap_or(Vec3::Y).cross(n)) };
    let p = clean(n * o.dot(n));
    Frame::new(p, n, x).unwrap_or(Frame::WORLD)
}

/// The same way round for the same line.
pub(crate) fn upward(d: Vec3) -> Vec3 {
    let k = [d.z, d.x, d.y].into_iter().max_by(|a, b| (a.abs() + 1e-9).total_cmp(&b.abs())).unwrap_or(1.0);
    if k < 0.0 { -d } else { d }
}

impl Run<'_> {
    pub fn frame(&self, on: &On) -> Do<Frame> {
        Ok(match on {
            On::Top => flat(Vec3::ZERO, Vec3::Z),
            On::Front => flat(Vec3::ZERO, -Vec3::Y),
            On::Right => flat(Vec3::ZERO, Vec3::X),
            On::Plane(s) => return self.planes.get(s).copied().ok_or_else(|| Fault::new(say!("The plane this step is on is gone")).into()),
            On::Face(f) => {
                let (b, i) = self.any_face(f)?;
                if b.body.mesh().is_some() { return no(say!("A mesh has no flat faces to stand on. Take a plane, or give it faces with Mesh to solid")); }
                match lies(&b.body)?[i].sits { Sits::Plane { o, n } => flat(o, n), _ => return no(say!("The face this step is on is not flat any more")) }
            }
        })
    }

    /// A point on the line and its direction. X, Y and Z go through `o`.
    pub fn axis(&self, a: &Axis, o: Vec3) -> Do<(Vec3, Vec3)> {
        Ok(match a {
            Axis::X => (o, Vec3::X),
            Axis::Y => (o, Vec3::Y),
            Axis::Z => (o, Vec3::Z),
            Axis::Face(f) => {
                let (b, i) = self.any_face(f)?;
                match lies(&b.body)?[i].sits {
                    Sits::Plane { n, .. } => (vec(b.faces[i].near), n),
                    Sits::Cylinder { o, axis, .. } | Sits::Cone { tip: o, axis, .. } | Sits::Torus { o, axis, .. } => (o, upward(axis)),
                    Sits::Sphere { o, .. } => (o, Vec3::Z),
                    Sits::Other => return no(say!("This face has no middle line to turn around")),
                }
            }
            Axis::Edge(e) => {
                let (b, i) = self.any_edge(e)?;
                let e = &b.body.edges()?[i];
                match e.kind { EdgeKind::Line { dir } => (e.mid, upward(dir)), EdgeKind::Circle { center, axis, .. } => (center, upward(axis)), EdgeKind::Other => return no(say!("This edge is neither straight nor round")) }
            }
            Axis::Step(s) => *self.axles.get(s).ok_or_else(|| Fault::new(say!("The axis it goes by is gone")))?,
            Axis::Line((s, l)) => {
                let flat = self.flat(*s)?;
                let Some((_, p)) = flat.plan.every.iter().find(|p| p.0 == *l) else { return no(say!("The line it goes by is gone")) };
                let up = |p: app_sketch::Point2| flat.frame.to_world(Vec3::new(p.x, p.y, 0.0));
                match *p {
                    app_sketch::Piece::Line { a, b } => (up(a), (up(b) - up(a)).normalized().ok_or_else(|| Fault::new(say!("The line it goes by has no length")))?),
                    app_sketch::Piece::Arc { c, .. } => (up(c), flat.frame.z()),
                    app_sketch::Piece::Free(ref f) => match f.exact() { app_sketch::Exact::Ellipse { c, .. } => (up(c), flat.frame.z()), app_sketch::Exact::Spline { .. } => return no(say!("A spline has no middle to turn around")) },
                }
            }
        })
    }

    /// The place of a body in the list, and of the face in it.
    pub fn face(&self, f: &Face) -> Do<(usize, usize)> {
        if f.is_beside() { return no(say!("This belongs to another part, and only its own faces can be changed here")); }
        match Self::face_in(&self.bodies, f) { Some((b, i)) => { self.found(f, self.bodies[b].faces[i]); Ok((b, i)) } None => no(say!("The face it was on is gone")) }
    }
    pub(crate) fn face_in(bodies: &[Solid], f: &Face) -> Option<(usize, usize)> {
        let near = vec(f.near);
        let mut best: Option<(u8, f64, usize, usize)> = None;
        for (b, s) in bodies.iter().enumerate() {
            for (i, g) in s.faces.iter().enumerate() {
                let class = if g == f { 0 } else if g.step == f.step && g.side.alike(f.side) { if g.copy == f.copy { 1 } else { 2 } } else { continue };
                let hit = (class, near.dist(vec(g.near)), b, i);
                if best.is_none_or(|k| (hit.0, hit.1) < (k.0, k.1)) { best = Some(hit); }
            }
        }
        // Another name for the same place, after a line was drawn anew.
        best.filter(|(c, d, ..)| *c == 0 || *d < 0.5).map(|(_, _, b, i)| (b, i))
    }

    pub fn edge(&self, e: &Edge) -> Do<(usize, usize)> {
        if e.is_beside() { return no(say!("This belongs to another part, and only its own edges can be changed here")); }
        match Self::edge_in(&self.bodies, e)? {
            Some((b, i)) => { let q = &self.bodies[b].body.edges()?[i]; self.found_edge(e, Edge::new(self.bodies[b].faces[q.faces[0]], self.bodies[b].faces[q.faces[1]], pos(q.mid))); Ok((b, i)) }
            None => no(say!("This edge is gone")),
        }
    }
    pub(crate) fn edge_in(bodies: &[Solid], e: &Edge) -> Do<Option<(usize, usize)>> {
        let near = vec(e.near);
        let mut best: Option<(u8, f64, usize, usize)> = None;
        for (b, s) in bodies.iter().enumerate() {
            let like = |g: &Face, f: &Face| if g == f { Some(0) } else if g.step == f.step && g.side.alike(f.side) { Some(1) } else { None };
            for (i, q) in s.body.edges()?.iter().enumerate() {
                let (g, h) = (&s.faces[q.faces[0]], &s.faces[q.faces[1]]);
                let class = [(g, h), (h, g)].into_iter().filter_map(|(g, h)| Some(like(g, &e.a)? + like(h, &e.b)?)).min();
                let Some(class) = class else { continue };
                let hit = (class.min(1), near.dist(q.mid), b, i);
                if best.is_none_or(|k| (hit.0, hit.1) < (k.0, k.1)) { best = Some(hit); }
            }
        }
        Ok(best.filter(|(c, d, ..)| *c == 0 || *d < 0.5).map(|(_, _, b, i)| (b, i)))
    }

    /// The edges a round works on, for every body. A face stands for all edges around it.
    pub fn edges(&self, id: u32, picks: &[Pick]) -> Do<BTreeMap<usize, Vec<usize>>> {
        let mut out: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        let mut lost = vec![];
        for (k, p) in picks.iter().enumerate() {
            match p {
                Pick::Edge(e) => match self.edge(e) { Ok((b, i)) => { out.entry(b).or_default().insert(i); } Err(_) => lost.push(k) },
                Pick::Face(f) => match self.face(f) {
                    Ok((b, _)) if self.bodies[b].body.mesh().is_some() => return no(say!("A mesh has no faces and edges, only triangles. Mesh to solid gives it some")),
                    Ok((b, i)) => for (k, e) in self.bodies[b].body.edges()?.iter().enumerate() { if e.faces.contains(&i) && e.faces[0] != e.faces[1] && e.bend != Bend::Smooth { out.entry(b).or_default().insert(k); } },
                    Err(_) => lost.push(k),
                },
            }
        }
        if picks.is_empty() { return no(say!("Pick the edges first")); }
        if out.is_empty() { return Err(Fault::new(if lost.is_empty() { say!("There is no corner here: the faces already meet smoothly") } else { say!("Its edges are gone") }).fix(say!("Delete this step"), Mend::Delete(id)).into()); }
        if !lost.is_empty() { self.remark(Fault::new(say!("One of its edges is gone|{} of its edges are gone", lost.len())).fix(if lost.len() == 1 { say!("Forget it") } else { say!("Forget them") }, Mend::Drop(id, lost))); }
        Ok(out.into_iter().map(|(b, e)| (b, e.into_iter().collect())).collect())
    }

    /// Faces, for every body.
    pub fn faces(&self, id: u32, all: &[Face]) -> Do<BTreeMap<usize, Vec<usize>>> {
        let mut out: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        let mut lost = vec![];
        for (k, f) in all.iter().enumerate() { match self.face(f) { Ok((b, i)) => { out.entry(b).or_default().insert(i); } Err(_) => lost.push(k) } }
        if out.is_empty() && !all.is_empty() { return Err(Fault::new(say!("Its faces are gone")).fix(say!("Delete this step"), Mend::Delete(id)).into()); }
        if !lost.is_empty() { self.remark(Fault::new(say!("One of its faces is gone|{} of its faces are gone", lost.len())).fix(if lost.len() == 1 { say!("Forget it") } else { say!("Forget them") }, Mend::Drop(id, lost))); }
        Ok(out.into_iter().map(|(b, e)| (b, e.into_iter().collect())).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_stand_upright() {
        for (n, x, y) in [(Vec3::Z, Vec3::X, Vec3::Y), (-Vec3::Z, Vec3::X, -Vec3::Y), (-Vec3::Y, Vec3::X, Vec3::Z), (Vec3::Y, -Vec3::X, Vec3::Z), (Vec3::X, Vec3::Y, Vec3::Z), (-Vec3::X, -Vec3::Y, Vec3::Z)] {
            let f = flat(n * 5.0 + x * 3.0, n);
            assert_eq!((f.x(), f.y(), f.z(), f.origin()), (x, y, n, n * 5.0));
        }
        let f = flat(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0).normalized().unwrap());
        assert!(f.y().z > 0.8 && f.x().z.abs() < 1e-12);
        assert_eq!(upward(Vec3::new(0.0, 0.0, -1.0)), Vec3::Z);
    }
}

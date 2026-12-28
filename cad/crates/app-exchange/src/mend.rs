//! Fusion and SolidWorks leave the seams of round faces out. The kernel puts them back when it reads, but not in two cases, which
//! are put right here before: a round face whose two rims begin on opposite sides, and a cap of a ball with one rim. A round
//! edge between two full circles gets its seam here too: the kernel cannot tell which part of the whole ring it is, and took
//! the other one if the angle passes zero in between.
use crate::sketch::{point3, vec3};
use cadmpeg_ir::document::Topology;
use cadmpeg_ir::geometry::analytic::{CircleCurve, SphereSurface, TorusSurface};
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry, SolvedSurfaceGeometry, SurfaceGeometry};
use cadmpeg_ir::ids::{CoedgeId, CurveId, EdgeId, PointId, VertexId};
use cadmpeg_ir::math::{Point3, Vector3};
use cadmpeg_ir::topology::{Coedge, Edge, EdgeCarrier, EdgeEnds, FaceLoops, ParameterInterval, Point, Sense, Vertex};
use cadmpeg_ir::units::FinitePoint3;
use kern_math::Vec3;
use std::collections::{HashMap, HashSet};

/// A full circle that is the whole border of a face on one side.
#[derive(Clone)]
struct Rim { coedge: CoedgeId, edge: EdgeId, vertex: VertexId, center: Vec3, axis: Vec3, r: f64, forward: bool }

fn dir(v: Vec3) -> Vector3 { Vector3 { x: v.x, y: v.y, z: v.z } }
fn pos(v: Vec3) -> Point3 { Point3 { x: v.x, y: v.y, z: v.z } }
fn square(a: Vec3) -> Option<Vec3> { a.cross(if a.x.abs() < 0.6 { Vec3::X } else { Vec3::Y }).normalized() }

pub fn seams(t: &mut Topology) {
    let edges: HashMap<&EdgeId, &Edge> = t.edges.iter().map(|e| (&e.id, e)).collect();
    let curves: HashMap<&CurveId, &Curve> = t.curves.iter().map(|c| (&c.id, c)).collect();
    let coedges: HashMap<&CoedgeId, &Coedge> = t.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut rims: HashMap<_, Vec<Rim>> = HashMap::new();
    let mut loops: HashMap<_, usize> = HashMap::new();
    for l in &t.loops {
        *loops.entry(l.face.clone()).or_default() += 1;
        let ([c], []) = (l.coedges(), l.anchored_vertex_uses()) else { continue };
        let Some(c) = coedges.get(c) else { continue };
        let Some(e) = edges.get(&c.edge) else { continue };
        let Some(ends) = e.ends.as_ref().filter(|n| n.start == n.end) else { continue };
        let Some(SolvedCurveGeometry::Circle(k)) = e.curve().and_then(|k| curves.get(k)).and_then(|k| k.geometry.solved()) else { continue };
        rims.entry(l.face.clone()).or_default().push(Rim { coedge: c.id.clone(), edge: e.id.clone(), vertex: ends.start.clone(), center: point3(k.center()), axis: vec3(k.frame().axis().as_raw()), r: k.radius().get(), forward: c.sense == Sense::Forward });
    }
    // Corners where other edges end cannot be moved.
    let mut uses: HashMap<VertexId, HashSet<EdgeId>> = HashMap::new();
    for e in &t.edges { for v in e.vertices() { uses.entry(v.clone()).or_default().insert(e.id.clone()); } }
    let points: HashMap<VertexId, PointId> = t.vertices.iter().map(|v| (v.id.clone(), v.point.clone())).collect();
    let mut at: HashMap<PointId, Vec3> = t.points.iter().map(|p| (p.id.clone(), point3(p.position()))).collect();
    let out = |at: &HashMap<PointId, Vec3>, r: &Rim| points.get(&r.vertex).and_then(|p| at.get(p)).and_then(|p| (*p - r.center - r.axis * (*p - r.center).dot(r.axis)).normalized());

    // Rims that share a face have to begin on the same side, and so do those they share others with.
    let groups: Vec<Vec<Rim>> = t.faces.iter().filter_map(|f| {
        let l = rims.get(&f.id)?;
        let round = !matches!(t.surfaces.iter().find(|s| s.id == f.surface)?.geometry.solved()?, SolvedSurfaceGeometry::Plane(_) | SolvedSurfaceGeometry::Nurbs(_));
        let line = l.iter().all(|r| r.axis.cross(l[0].axis).norm() < 1e-9 && (r.center - l[0].center).cross(l[0].axis).norm() < 1e-6);
        (round && line && l.len() > 1).then(|| l.clone())
    }).collect();
    let mut done: HashSet<EdgeId> = HashSet::new();
    let mut moved: HashSet<EdgeId> = HashSet::new();
    for i in 0..groups.len() {
        if done.contains(&groups[i][0].edge) { continue; }
        let mut all: Vec<Rim> = groups[i].clone();
        loop {
            let more: Vec<Rim> = groups.iter().filter(|g| g.iter().any(|r| all.iter().any(|a| a.edge == r.edge))).flatten().filter(|r| !all.iter().any(|a| a.edge == r.edge)).cloned().collect();
            if more.is_empty() { break; }
            for m in more { if !all.iter().any(|a| a.edge == m.edge) { all.push(m); } }
        }
        done.extend(all.iter().map(|r| r.edge.clone()));
        let free = |r: &Rim| uses.get(&r.vertex).is_none_or(|u| u.len() == 1);
        let Some(to) = all.iter().find(|r| !free(r)).or(all.first()).and_then(|r| out(&at, r)) else { continue };
        for r in all.iter().filter(|r| free(r)) {
            if out(&at, r).is_some_and(|d| d.dist(to) < 1e-9) { continue; }
            if let Some(p) = points.get(&r.vertex) { at.insert(p.clone(), r.center + to * r.r); moved.insert(r.edge.clone()); }
        }
    }

    // A cap gets a line from its rim up to the pole, there and back.
    struct Cap { rim: Rim, surface: SphereSurface, center: Vec3, pole: Vec3, side: Vec3, r: f64, face: usize }
    let mut caps = vec![];
    for (i, f) in t.faces.iter().enumerate() {
        let (Some([rim]), Some(1)) = (rims.get(&f.id).map(Vec::as_slice), loops.get(&f.id)) else { continue };
        let Some(SolvedSurfaceGeometry::Sphere(s)) = t.surfaces.iter().find(|s| s.id == f.surface).and_then(|s| s.geometry.solved()) else { continue };
        let (c, r) = (point3(s.center()), s.radius().get());
        // The face lies to the left of its rim, looked at from outside of the solid.
        let up = [rim.forward, f.sense == Sense::Forward, r > 0.0].iter().filter(|b| !**b).count() % 2 == 0;
        let axis = if up { rim.axis } else { -rim.axis };
        let Some(side) = out(&at, rim) else { continue };
        let Ok(surface) = SphereSurface::try_new(pos(c), dir(rim.axis), dir(side), r) else { continue };
        caps.push(Cap { rim: rim.clone(), surface, center: c, pole: c + axis * r.abs(), side, r: r.abs(), face: i });
    }
    // The part of a ring between two rims gets a line across, there and back.
    struct Band { from: Rim, to: Rim, surface: TorusSurface, center: Vec3, axis: Vec3, start: Vec3, r: f64, angle: f64, face: usize }
    let mut bands = vec![];
    for (i, f) in t.faces.iter().enumerate() {
        let (Some([a, b]), Some(2)) = (rims.get(&f.id).map(Vec::as_slice), loops.get(&f.id)) else { continue };
        let Some(SolvedSurfaceGeometry::Torus(s)) = t.surfaces.iter().find(|s| s.id == f.surface).and_then(|s| s.geometry.solved()) else { continue };
        let (axis, r) = (vec3(s.frame().axis().as_raw()), s.minor_radius().get());
        let (Some(side), Some(other)) = (out(&at, a), out(&at, b)) else { continue };
        if r <= 0.0 || side.dist(other) > 1e-9 { continue; }
        let center = point3(s.center()) + side * s.major_radius().get();
        // Where on the small circle a rim begins, and whether the face lies on the side where the angle grows.
        let look = |m: &Rim| {
            let w = (m.center + side * m.r - center).normalized()?;
            let along = m.axis.cross(side) * if m.forward { 1.0 } else { -1.0 };
            let left = (w * if f.sense == Sense::Forward { 1.0 } else { -1.0 }).cross(along);
            Some((w.dot(axis).atan2(w.dot(side)), left.dot(axis * w.dot(side) - side * w.dot(axis)) > 0.0, w))
        };
        let (Some(x), Some(y)) = (look(a), look(b)) else { continue };
        if x.1 == y.1 { continue; }
        let ((from, p), (to, q)) = if x.1 { ((a, x), (b, y)) } else { ((b, y), (a, x)) };
        let angle = (q.0 - p.0).rem_euclid(std::f64::consts::TAU);
        if !(1e-9..std::f64::consts::TAU - 1e-9).contains(&angle) { continue; }
        // The seam of the surface itself runs where the line does.
        let Ok(surface) = TorusSurface::try_new(s.center().get(), dir(axis), dir(side), s.major_radius().get(), r) else { continue };
        bands.push(Band { from: from.clone(), to: to.clone(), surface, center, axis: side.cross(axis), start: p.2, r, angle, face: i });
    }
    for p in &mut t.points { if let Some(q) = at.get(&p.id) && q.dist(point3(p.position())) > 0.0 && let Some(q) = FinitePoint3::new(pos(*q)) { p.set_position(q); } }
    for e in &mut t.edges { if moved.contains(&e.id) && let Some(c) = e.curve().cloned() { e.carrier = EdgeCarrier::Curve(c); } }
    for c in &mut t.coedges { if moved.contains(&c.edge) { c.pcurves.clear(); c.use_curve = None; } }
    for (n, c) in caps.into_iter().enumerate() { cap(t, n, &c.rim, c.surface, c.center, c.pole, c.side, c.r, c.face); }
    for (n, b) in bands.into_iter().enumerate() { let _ = band(t, n, &b.from, &b.to, b.surface, b.center, b.axis, b.start, b.r, b.angle, b.face); }
}

#[allow(clippy::too_many_arguments)]
fn band(t: &mut Topology, n: usize, from: &Rim, to: &Rim, surface: TorusSurface, center: Vec3, axis: Vec3, start: Vec3, r: f64, angle: f64, face: usize) -> Option<()> {
    let name = |k: &str| format!("exchange:band:{k}#{n}");
    let (curve, edge) = (CurveId::mint(name("curve")).ok()?, EdgeId::mint(name("edge")).ok()?);
    let (there, back) = (CoedgeId::mint(name("there")).ok()?, CoedgeId::mint(name("back")).ok()?);
    let circle = CircleCurve::try_new(pos(center), dir(axis), dir(start), r).ok()?;
    let range = ParameterInterval::new([0.0, angle]).ok()?;
    let of = |t: &Topology, r: &Rim| t.coedges.iter().find(|c| c.id == r.coedge).map(|c| c.owner_loop.clone());
    let (owner, gone) = (of(t, from)?, of(t, to)?);
    t.loops.iter_mut().find(|l| l.id == owner)?.replace_ring(vec![from.coedge.clone(), there.clone(), to.coedge.clone(), back.clone()], vec![]).ok()?;
    t.loops.retain(|l| l.id != gone);
    let mut own = t.surfaces.iter().find(|s| s.id == t.faces[face].surface)?.clone();
    own.id = cadmpeg_ir::ids::SurfaceId::mint(name("surface")).ok()?;
    own.geometry = SurfaceGeometry::Solved(SolvedSurfaceGeometry::Torus(surface));
    t.faces[face].surface = own.id.clone();
    t.surfaces.push(own);
    t.faces[face].loops = FaceLoops::unspecified(vec![owner.clone()]);
    t.curves.push(Curve { id: curve.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Circle(circle)), parameter_range: None, source_object: None });
    t.edges.push(Edge { id: edge.clone(), carrier: EdgeCarrier::Bounded(curve, range), ends: Some(EdgeEnds::new(from.vertex.clone(), to.vertex.clone())), tolerance: None });
    for c in &mut t.coedges { if c.id == from.coedge || c.id == to.coedge { c.owner_loop = owner.clone(); c.pcurves.clear(); c.use_curve = None; } }
    for (id, other, sense) in [(there.clone(), back.clone(), Sense::Forward), (back, there, Sense::Reversed)] { t.coedges.push(Coedge { id, owner_loop: owner.clone(), edge: edge.clone(), radial_next: other, sense, pcurves: vec![], use_curve: None }); }
    Some(())
}

#[allow(clippy::too_many_arguments)]
fn cap(t: &mut Topology, n: usize, rim: &Rim, surface: SphereSurface, center: Vec3, pole: Vec3, side: Vec3, r: f64, face: usize) -> Option<()> {
    let start = rim.center + side * rim.r;
    let (from, to) = ((start - center).normalized()?, (pole - center).normalized()?);
    let axis = from.cross(to).normalized().or_else(|| square(from))?;
    let angle = from.cross(to).norm().atan2(from.dot(to));
    let name = |k: &str| format!("exchange:seam:{k}#{n}");
    let (point, vertex, curve, edge) = (PointId::mint(name("point")).ok()?, VertexId::mint(name("vertex")).ok()?, CurveId::mint(name("curve")).ok()?, EdgeId::mint(name("edge")).ok()?);
    let (up, down) = (CoedgeId::mint(name("up")).ok()?, CoedgeId::mint(name("down")).ok()?);
    let circle = CircleCurve::try_new(pos(center), dir(axis), dir(from), r).ok()?;
    let owner = t.coedges.iter().find(|c| c.id == rim.coedge)?.owner_loop.clone();
    // The carrier may serve other faces too, so this one gets its own.
    let mut own = t.surfaces.iter().find(|s| s.id == t.faces[face].surface)?.clone();
    own.id = cadmpeg_ir::ids::SurfaceId::mint(name("surface")).ok()?;
    own.geometry = SurfaceGeometry::Solved(SolvedSurfaceGeometry::Sphere(surface));
    let range = ParameterInterval::new([0.0, angle]).ok()?;
    t.loops.iter_mut().find(|l| l.id == owner)?.replace_ring(vec![rim.coedge.clone(), up.clone(), down.clone()], vec![]).ok()?;
    t.faces[face].surface = own.id.clone();
    t.surfaces.push(own);
    t.points.push(Point::new(point.clone(), FinitePoint3::new(pos(pole))?, None));
    t.vertices.push(Vertex { id: vertex.clone(), point, tolerance: None });
    t.curves.push(Curve { id: curve.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Circle(circle)), parameter_range: None, source_object: None });
    t.edges.push(Edge { id: edge.clone(), carrier: EdgeCarrier::Bounded(curve, range), ends: Some(EdgeEnds::new(rim.vertex.clone(), vertex)), tolerance: None });
    for (id, other, sense) in [(up.clone(), down.clone(), Sense::Forward), (down, up, Sense::Reversed)] { t.coedges.push(Coedge { id, owner_loop: owner.clone(), edge: edge.clone(), radial_next: other, sense, pcurves: vec![], use_curve: None }); }
    if let Some(c) = t.coedges.iter_mut().find(|c| c.id == rim.coedge) { c.pcurves.clear(); c.use_curve = None; }
    Some(())
}

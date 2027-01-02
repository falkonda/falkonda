//! Fusion and SolidWorks leave the seams of round faces out. The kernel puts them back when it reads, but not in two cases, which
//! are put right here before: a round face whose two rims begin on opposite sides, and a cap of a ball with one rim. A round
//! edge between two full circles gets its seam here too: the kernel cannot tell which part of the whole ring it is, and took
//! the other one if the angle passes zero in between. And round faces for which the file has a rule but no shape are filled in
//! between their edges.
use crate::sketch::{point3, vec3};
use crate::spline::Rows;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::eval::{admission::EvaluationAdmission, model_curve_point_by_id};
use cadmpeg_ir::index::ModelIndex;
use cadmpeg_ir::geometry::analytic::{CircleCurve, ConeSurface, CylinderSurface, LineCurve, PlaneSurface, SphereSurface, TorusSurface};
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry, SolvedSurfaceGeometry, SurfaceGeometry};
use cadmpeg_ir::geometry::procedural_curves::ProceduralCurveDefinition as Way;
use cadmpeg_ir::geometry::procedural_surfaces::ProceduralSurfaceDefinition as Rule;
use cadmpeg_ir::geometry::blends::{BlendCrossSection, BlendRadiusLaw};
use cadmpeg_ir::geometry::nurbs::{NurbsCurve, NurbsPoleGrid, NurbsSurface, NurbsSurfaceAxis, WeightedPole3};
use cadmpeg_ir::ids::{CoedgeId, CurveId, EdgeId, PointId, VertexId};
use cadmpeg_ir::math::{Point3, Vector3};
use cadmpeg_ir::topology::{Coedge, Edge, EdgeCarrier, EdgeEnds, Point, Sense, Vertex};
use cadmpeg_ir::scalar::{FinitePoint3, NonZeroReal, ParameterInterval};
use kern_math::Vec3;
use std::collections::{HashMap, HashSet};

/// The line across a part of a ring, from one rim to the other.
struct Band { ends: [Vec3; 2], surface: SolvedSurfaceGeometry, center: Vec3, axis: Vec3, start: Vec3, r: f64, angle: f64, face: usize }
/// A full circle that is the whole border of a face on one side.
#[derive(Clone)]
struct Rim { coedge: CoedgeId, edge: EdgeId, vertex: VertexId, center: Vec3, axis: Vec3, r: f64, forward: bool }

fn dir(v: Vec3) -> Vector3 { Vector3 { x: v.x, y: v.y, z: v.z } }
fn pos(v: Vec3) -> Point3 { Point3 { x: v.x, y: v.y, z: v.z } }
fn square(a: Vec3) -> Option<Vec3> { a.cross(if a.x.abs() < 0.6 { Vec3::X } else { Vec3::Y }).normalized() }

/// A closed spline of the kernel has one lone knot before its beginning and one behind its end, a turn away. They change nothing, and
/// Fusion wants all knots of an end at the end.
pub fn ends(t: &mut Topology) {
    let put = |k: &[f64]| { let n = k.len(); let mut k = k.to_vec(); if n > 3 { (k[0], k[n - 1]) = (k[1], k[n - 2]); } k };
    let lone = |k: &[f64], degree: u32| { let (n, d) = (k.len(), degree as usize); n > 2 * d + 1 && k[0] < k[1] && k[1] == k[d] && k[n - 1] > k[n - 2] && k[n - 2] == k[n - 1 - d] };
    for c in &mut t.curves {
        if let CurveGeometry::Solved(SolvedCurveGeometry::Nurbs(c)) = &mut c.geometry && c.periodic() && lone(c.knots(), c.degree()) { let k = put(c.knots()); c.edit_knots(|o| o.copy_from_slice(&k)).ok(); }
    }
    for s in &mut t.surfaces {
        let SurfaceGeometry::Solved(SolvedSurfaceGeometry::Nurbs(s)) = &mut s.geometry else { continue };
        let axis = |k: &[f64], d: u32, round: bool| NurbsSurfaceAxis::new(d, if round && lone(k, d) { put(k) } else { k.to_vec() }, round);
        let (u, v) = (axis(s.u_knots(), s.u_degree(), s.u_periodic()), axis(s.v_knots(), s.v_degree(), s.v_periodic()));
        if let Ok(n) = NurbsSurface::new(u, v, s.pole_grid().clone(), s.normal_reversed()) { *s = n; }
    }
}

/// A part of a circle turned around an axis is a ball or a ring. SolidWorks often keeps it as the turned curve.
pub fn turned(t: &mut Topology) {
    let mut found: Vec<(usize, SolvedSurfaceGeometry, bool, Option<Vec3>)> = vec![];
    for (i, f) in t.faces.iter().enumerate() {
        let Some(SurfaceGeometry::Procedural { construction, cache: None }) = t.surfaces.iter().find(|s| s.id == f.surface).map(|s| &s.geometry) else { continue };
        let Some(Rule::AxisRevolution(q)) = t.procedural_surfaces.iter().find(|p| p.id == *construction).map(|p| p.definition()) else { continue };
        let Some(own) = t.curves.iter().find(|c| c.id == *q.directrix()) else { continue };
        // (FreeCAD says which circle, and which part of it)
        let part = match &own.geometry {
            CurveGeometry::Procedural { construction, .. } => t.procedural_curves.iter().find(|p| p.id == *construction).and_then(|p| if let Way::Subset(s) = p.definition() { Some(s) } else { None }),
            _ => None,
        };
        let Some(own) = part.map_or(Some(own), |s| t.curves.iter().find(|c| c.id == *s.source())) else { continue };
        let ahead = part.is_none_or(|s| *s.sense());
        let range = part.map(|s| s.parameter_range().endpoints()).or(own.parameter_range.map(|r| r.endpoints()));
        let Some(SolvedCurveGeometry::Circle(k)) = own.geometry.solved() else { continue };
        let (o, d, c, n, x, r) = (point3(q.axis_origin()), vec3(q.axis_direction().as_raw()), point3(k.center()), vec3(k.frame().axis().as_raw()), vec3(k.frame().reference().as_raw()), k.radius().get());
        // The circle lies in one plane with the axis.
        if n.dot(d).abs() > 1e-9 || (o - c).dot(n).abs() > 1e-6 { continue; }
        let foot = o + d * (c - o).dot(d);
        // A ball that is cut once is best seen from there: then one of its poles is in the face, not both.
        let around = || {
            let mut l = t.loops.iter().filter(|l| l.face == f.id && !l.coedges().is_empty());
            let (Some(l), None) = (l.next(), l.next()) else { return None };
            let p: Vec<Vec3> = l.coedges().iter().filter_map(|c| crate::slit::enters(t, c).and_then(|v| crate::slit::place(t, &v))).collect();
            (0..p.len()).fold(Vec3::ZERO, |s, i| s + (p[i] - foot).cross(p[(i + 1) % p.len()] - foot)).normalized().filter(|_| p.len() > 2)
        };
        let around = if foot.dist(c) < 1e-6 { around() } else { None };
        let made = if foot.dist(c) < 1e-6 { let d = around.unwrap_or(d); square(d).and_then(|side| SphereSurface::try_new(pos(foot), dir(d), dir(side), r).ok()).map(SolvedSurfaceGeometry::Sphere) }
            else { (c - foot).normalized().filter(|_| foot.dist(c) > r + 1e-6).and_then(|side| TorusSurface::try_new(pos(foot), dir(d), dir(side), foot.dist(c), r).ok()).map(SolvedSurfaceGeometry::Torus) };
        // A ring that would cut itself is no ring in a STEP file, and near the axis nobody can tell its two sides apart. As a spline it is exact too.
        let made = made.or_else(|| {
            let [a, b] = range.filter(|r| (r[1] - r[0]).abs() < std::f64::consts::PI)?;
            let row = crate::spline::Rows::arc(c, x * r, n.cross(x) * r, a.min(b), a.max(b))?;
            let side = (c - foot).normalized()?;
            row.points(0).iter().all(|p| (*p - o).dot(side) > 1e-6).then_some(())?;
            row.around(o, d).map(SolvedSurfaceGeometry::Nurbs)
        });
        // The turned curve looks to where its turn and its own direction say, the ball always outwards.
        let y = n.cross(x);
        // (in the middle of the part that is turned, if the file says which that is)
        let part = range.map(|[a, b]| { let (s, c) = (0.5 * (a + b)).sin_cos(); (x * c + y * s, y * c - x * s) });
        let Some((p, along)) = part.into_iter().chain([(x, y), (y, -x), (x + y, y - x)]).find(|(w, _)| d.cross(c + w.normalized().unwrap_or(*w) * r - o).norm() > 1e-3 * r) else { continue };
        let p = p.normalized().unwrap_or(p);
        let out = if matches!(made, Some(SolvedSurfaceGeometry::Nurbs(_))) { ahead } else { (d.cross(c + p * r - o).cross(along).dot(p) > 0.0) == ahead };
        // The face lies to the left of its border, looked at from the side it shows.
        let pole = around.map(|d| foot + d * if (f.sense == Sense::Forward) == out { r } else { -r });
        if let Some(m) = made { found.push((i, m, out, pole)); }
    }
    let first = t.surfaces.len();
    for (n, (i, m, out, pole)) in found.into_iter().enumerate().map(|(n, f)| (first + n, f)) {
        let Ok(id) = cadmpeg_ir::ids::SurfaceId::mint(format!("exchange:turned:surface#{n}")) else { continue };
        let Some(mut own) = t.surfaces.iter().find(|s| s.id == t.faces[i].surface).cloned() else { continue };
        (own.id, own.geometry) = (id.clone(), SurfaceGeometry::Solved(m));
        t.surfaces.push(own);
        let f = &mut t.faces[i];
        f.surface = id;
        if !out { f.sense = if f.sense == Sense::Forward { Sense::Reversed } else { Sense::Forward }; }
        let l: HashSet<_> = f.loops.stated().cloned().collect();
        for c in &mut t.coedges { if l.contains(&c.owner_loop) { c.pcurves.clear(); c.use_curve = None; } }
        // Where the turned curve met its axis there was a tip. A ball has none.
        let tips: HashSet<_> = t.loops.iter().filter(|k| l.contains(&k.id) && k.coedges().is_empty()).map(|k| k.id.clone()).collect();
        if !tips.is_empty() && tips.len() < l.len() {
            t.faces[i].loops = cadmpeg_ir::topology::FaceLoops::unspecified(t.faces[i].loops.stated().filter(|k| !tips.contains(k)).cloned().collect());
            t.loops.retain(|k| !tips.contains(&k.id));
        }
        if let Some(p) = pole { let _ = tip(t, i, p, n); }
    }
}

/// A spline surface that goes straight from one full circle to another around the same axis is a cylinder or a cone, and so is
/// a straight line that was turned around an axis. Across the axis that is a plane.
fn straight(t: &mut Topology) {
    let mut made: HashMap<_, Option<(cadmpeg_ir::ids::SurfaceId, bool)>> = HashMap::new();
    let mut new = vec![];
    for s in &t.surfaces {
        let made_of = match &s.geometry {
            SurfaceGeometry::Procedural { construction, cache: None } => match t.procedural_surfaces.iter().find(|p| p.id == *construction).map(|p| p.definition()) { Some(Rule::AxisRevolution(q)) => spin(t, q.directrix(), point3(q.axis_origin()), vec3(q.axis_direction().as_raw())), _ => None },
            g => match g.solved() { Some(SolvedSurfaceGeometry::Nurbs(n)) => round(n), _ => None },
        };
        let Some((g, out)) = made_of else { continue };
        let Ok(id) = cadmpeg_ir::ids::SurfaceId::mint(format!("exchange:round:surface#{}", new.len())) else { continue };
        made.insert(s.id.clone(), Some((id.clone(), out)));
        new.push(cadmpeg_ir::geometry::Surface { id, geometry: SurfaceGeometry::Solved(g), ..s.clone() });
    }
    t.surfaces.extend(new);
    let mut bare = HashSet::new();
    for f in &mut t.faces {
        let Some(Some((id, out))) = made.get(&f.surface) else { continue };
        f.surface = id.clone();
        if !out { f.sense = if f.sense == Sense::Forward { Sense::Reversed } else { Sense::Forward }; }
        bare.extend(f.loops.stated().cloned());
    }
    for c in &mut t.coedges { if bare.contains(&c.owner_loop) { c.pcurves.clear(); c.use_curve = None; } }
}
/// What a straight line leaves that is turned around an axis, and whether both look the same way.
fn spin(t: &Topology, line: &CurveId, o: Vec3, z: Vec3) -> Option<(SolvedSurfaceGeometry, bool)> {
    let (p, q) = match t.curves.iter().find(|c| c.id == *line)?.geometry.solved()? {
        SolvedCurveGeometry::Line(l) => { let a = point3(l.origin()); (a, a + vec3(l.direction().as_raw())) }
        SolvedCurveGeometry::Nurbs(c) => { let l = along(c, 4)?; let (a, b) = (l[0], *l.last()?); let d = (b - a).normalized()?; l.iter().all(|p| (*p - a).cross(d).norm() < LOOSE).then_some((a, b))? }
        _ => return None,
    };
    spun_line(p, q, o, z)
}
/// The line from `p` to `q` turned around the axis.
pub fn spun_line(p: Vec3, q: Vec3, o: Vec3, z: Vec3) -> Option<(SolvedSurfaceGeometry, bool)> {
    let out = |p: Vec3| p - o - z * (p - o).dot(z);
    let side = if out(p).norm() > out(q).norm() { out(p) } else { out(q) }.normalized()?;
    // The line lies in one plane with the axis.
    if [p, q].iter().any(|p| out(*p).cross(side).norm() > LOOSE) { return None; }
    let (r, w, a, b) = (out(p).dot(side), out(q).dot(side), (p - o).dot(z), (q - o).dot(z));
    // Turned at the end that is farther out, where the turn has a direction.
    let normal = z.cross(side).cross(q - p);
    let long = p.dist(q);
    if (b - a).abs() < 1e-6 * long { return Some((SolvedSurfaceGeometry::Plane(PlaneSurface::try_new(pos(o + z * a), dir(z), dir(side)).ok()?), normal.dot(z) > 0.0)); }
    let g = if (r - w).abs() < 1e-6 * long { SolvedSurfaceGeometry::Cylinder(CylinderSurface::try_new(pos(o + z * a), dir(z), dir(side), r).ok()?) } else {
        let steep = (w - r) / (b - a);
        let (at, small) = if r.min(w) < 0.0 { (a - r / steep, 0.0) } else if r < w { (a, r) } else { (b, w) };
        SolvedSurfaceGeometry::Cone(ConeSurface::try_new(pos(o + z * at), dir(z * steep.signum()), dir(side), small, 1.0, steep.abs().atan()).ok()?)
    };
    Some((g, normal.dot(side) > 0.0))
}
/// The cylinder or cone, and whether the spline surface looks outwards too.
fn round(s: &NurbsSurface) -> Option<(SolvedSurfaceGeometry, bool)> {
    let (u, v) = (Rows::surface(s, false), Rows::surface(s, true));
    let (own, first) = if v.rows() == 2 && u.width() == 2 { (u, true) } else if u.rows() == 2 && v.width() == 2 { (v, false) } else { return None };
    let own = own.closed()?;
    // One of the rims may be only a tip, and the tip may lie between them.
    let (a, b) = (circle(&own.points(0)), circle(&own.points(1)));
    let k = a.as_ref().or(b.as_ref())?;
    let (o, z) = (point3(k.center()), vec3(k.frame().axis().as_raw()));
    let [from, to] = own.ends();
    let line = |t: f64| (own.at(t, 0), own.at(t, 1));
    let ((p, q), (x, y)) = (line(from), line(from + 0.3 * (to - from)));
    let (g, out) = spun_line(p, q, o, z)?;
    // Both rims have to go round together, or the surface is twisted: every line across it has to lead to the same shape.
    let flat = |p: Vec3| { let d = p - o; (d.dot(z), (d - z * d.dot(z)).norm()) };
    if a.is_none() && own.points(0).iter().any(|c| c.dist(p) > LOOSE) || b.is_none() && own.points(1).iter().any(|c| c.dist(q) > LOOSE) { return None; }
    for f in [0.0, 0.25, 0.5, 1.0] { let (m, n) = (flat(p + (q - p) * f), flat(x + (y - x) * f)); if (m.0 - n.0).abs() > LOOSE || (m.1 - n.1).abs() > LOOSE { return None; } }
    Some((g, out == first))
}

/// A corner in the middle of a face, for its seam to run to.
fn tip(t: &mut Topology, face: usize, at: Vec3, n: usize) -> Option<()> {
    let name = |k: &str| format!("exchange:tip:{k}#{n}");
    let (point, vertex, id) = (PointId::mint(name("point")).ok()?, VertexId::mint(name("vertex")).ok()?, cadmpeg_ir::ids::LoopId::mint(name("loop")).ok()?);
    let place = FinitePoint3::new(pos(at))?;
    t.points.push(Point::new(point.clone(), place, None));
    t.vertices.push(Vertex { id: vertex.clone(), point, tolerance: None });
    t.loops.push(cadmpeg_ir::topology::Loop { id: id.clone(), face: t.faces[face].id.clone(), boundary: cadmpeg_ir::topology::LoopBoundary::Vertex { vertex, pcurves: vec![] } });
    let l = t.faces[face].loops.stated().cloned().chain([id]).collect();
    t.faces[face].loops = cadmpeg_ir::topology::FaceLoops::unspecified(l);
    Some(())
}

/// A closed edge of a round face that runs through the points of a circle is one. SolidWorks keeps where two surfaces meet as
/// points in a row, also where that is a circle.
fn circles(t: &mut Topology) {
    let round: HashSet<_> = t.surfaces.iter().filter(|s| matches!(s.geometry.solved(), Some(SolvedSurfaceGeometry::Sphere(_) | SolvedSurfaceGeometry::Torus(_) | SolvedSurfaceGeometry::Cone(_) | SolvedSurfaceGeometry::Cylinder(_)))).map(|s| &s.id).collect();
    let loops: HashSet<_> = t.faces.iter().filter(|f| round.contains(&f.surface)).flat_map(|f| f.loops.stated()).collect();
    let near: HashSet<_> = t.coedges.iter().filter(|c| loops.contains(&c.owner_loop)).map(|c| &c.edge).collect();
    let curves: HashMap<_, _> = t.curves.iter().map(|c| (&c.id, c)).collect();
    let mut found = vec![];
    for (i, e) in t.edges.iter().enumerate() {
        if !near.contains(&e.id) || e.ends.as_ref().is_none_or(|n| n.start != n.end) { continue; }
        let Some(SolvedCurveGeometry::Nurbs(c)) = e.curve().and_then(|c| curves.get(c)).and_then(|c| c.geometry.solved()) else { continue };
        let Some(l) = along(c, 4) else { continue };
        if let Some(g) = circle(&l) { found.push((i, g)); }
    }
    for (n, (i, g)) in found.into_iter().enumerate() {
        let Ok(id) = CurveId::mint(format!("exchange:circle:curve#{n}")) else { continue };
        t.curves.push(Curve { id: id.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Circle(g)), parameter_range: None, source_object: None });
        t.edges[i].carrier = EdgeCarrier::Curve(id);
        let e = t.edges[i].id.clone();
        for c in &mut t.coedges { if c.edge == e { c.pcurves.clear(); c.use_curve = None; } }
    }
}
/// Points of a curve, so many in each of its parts. Where the parts are straight their ends say it all.
pub fn along(c: &NurbsCurve, each: u32) -> Option<Vec<Vec3>> {
    let k: Vec<f64> = c.knots().iter().copied().collect();
    let mut at = k.clone();
    at.dedup();
    if c.degree() > 1 { at = at.windows(2).flat_map(|w| (0..each).map(move |j| w[0] + (w[1] - w[0]) * f64::from(j) / f64::from(each))).chain(at.last().copied()).collect(); }
    at.iter().map(|x| on(c, &k, *x)).collect()
}
/// The files round to a hundredth of a micrometre in metres.
const LOOSE: f64 = 5e-5;
/// An edge begins and ends this near to its corners.
const NEAR: f64 = 1e-3;
/// The whole circle that goes once through these points, beginning at the first.
fn circle(l: &[Vec3]) -> Option<CircleCurve> {
    let n = l.len();
    if n < 8 || l[0].dist(l[n - 1]) > LOOSE { return None; }
    let (a, b, c) = (l[0], l[n / 3], l[2 * n / 3]);
    let (u, v) = (b - a, c - a);
    let w = u.cross(v);
    let z = w.normalized()?;
    let o = a + (w.cross(u) * v.dot(v) + v.cross(w) * u.dot(u)) / (2.0 * w.dot(w));
    let r = a.dist(o);
    if r < 100.0 * LOOSE || l.iter().any(|p| (p.dist(o) - r).abs() > LOOSE || (*p - o).dot(z).abs() > LOOSE) { return None; }
    // Once around, always the same way.
    let steps: Vec<f64> = l.windows(2).map(|p| { let (x, y) = (p[0] - o, p[1] - o); x.cross(y).dot(z).atan2(x.dot(y)) }).collect();
    let (sum, way) = (steps.iter().sum::<f64>(), steps.iter().sum::<f64>().signum());
    if (sum.abs() - std::f64::consts::TAU).abs() > 1e-3 || steps.iter().any(|s| s * way < -1e-4) { return None; }
    let x = (a - o).normalized()?;
    CircleCurve::try_new(pos(o), dir(z * way), dir(x), r).ok()
}

pub fn seams(t: &mut Topology) {
    turned(t);
    straight(t);
    circles(t);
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
    let mut cuts = vec![];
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
        let Some(mut to) = all.iter().find(|r| !free(r)).or(all.first()).and_then(|r| out(&at, r)) else { continue };
        {
            // The line from rim to rim must not run through a hole.
            let own = |f: &cadmpeg_ir::topology::Face| rims.get(&f.id).is_some_and(|l| loops.get(&f.id).is_some_and(|n| *n > l.len()) && l.iter().any(|r| all.iter().any(|a| a.edge == r.edge)));
            let (o, z) = (all[0].center, all[0].axis);
            let holes: Vec<Vec<Vec3>> = t.faces.iter().filter(|f| own(f)).flat_map(|f| t.loops.iter().filter(|l| l.face == f.id)).filter_map(|l| {
                let way = l.coedges().iter().filter_map(|c| coedges.get(c)).filter(|c| !all.iter().any(|a| a.edge == c.edge)).map(|c| { let mut w = run(t, edges.get(&c.edge)?)?; if c.sense == Sense::Reversed { w.reverse(); } Some(w) }).collect::<Option<Vec<_>>>()?.concat();
                // A border that goes all the way round is in the way everywhere.
                (!way.is_empty() && turns(&way, o, z).abs() < 1.0).then_some(way)
            }).collect();
            let clear = |d: Vec3| { let far = |p: Vec3| (p - o).dot(z.cross(d)).atan2((p - o).dot(d)); !holes.iter().any(|l| l.windows(2).any(|w| { let (a, b) = (far(w[0]), far(w[1])); a * b <= 0.0 && (a - b).abs() < std::f64::consts::PI })) };
            let first = to;
            let around = (1..24).map(|i| { let a = std::f64::consts::TAU * f64::from(i) / 24.0; first * a.cos() + z.cross(first) * a.sin() });
            if !holes.is_empty() && !clear(to) && let Some(d) = all.iter().filter_map(|r| out(&at, r)).chain(around).find(|d| clear(*d)) {
                // Where a corner has to stay, the face gets a line at another place.
                if all.iter().all(free) { to = d; } else { for (i, f) in t.faces.iter().enumerate() { if own(f) && let Some([a, b]) = rims.get(&f.id).map(Vec::as_slice) { cuts.push((i, [a.center + d * a.r, b.center + d * b.r], d)); } } }
            }
        }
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
    let mut bands = vec![];
    for (i, f) in t.faces.iter().enumerate() {
        let (Some([a, b]), Some(2)) = (rims.get(&f.id).map(Vec::as_slice), loops.get(&f.id)) else { continue };
        // A zone of a ball is a ring whose tube is as wide as can be, around any axis.
        let (middle, wide, axis, r) = match t.surfaces.iter().find(|s| s.id == f.surface).and_then(|s| s.geometry.solved()) {
            Some(SolvedSurfaceGeometry::Torus(s)) => (point3(s.center()), s.major_radius().get(), vec3(s.frame().axis().as_raw()), s.minor_radius().get()),
            Some(SolvedSurfaceGeometry::Sphere(s)) => (point3(s.center()), 0.0, a.axis, s.radius().get()),
            _ => continue,
        };
        // The line begins where one of them does, the other gets a corner there if it has none.
        let Some(side) = out(&at, a) else { continue };
        if r <= 0.0 || a.axis.cross(axis).norm() > 1e-9 || b.axis.cross(axis).norm() > 1e-9 { continue; }
        // A tube wider than its ring crosses the axis. Inside of that it is a lens, whose tube lies on the other side.
        let far = |k: f64| ((a.center + side * a.r).dist(middle + side * (k * wide)) - r).abs();
        let lens = far(-1.0) < far(1.0);
        let over = if lens { -side } else { side };
        let center = middle + over * wide;
        // Where on the small circle a rim begins, and whether the face lies on the side where the angle grows.
        let look = |m: &Rim| {
            let w = (m.center + side * m.r - center).normalized()?;
            let along = m.axis.cross(side) * if m.forward { 1.0 } else { -1.0 };
            let left = (w * if f.sense == Sense::Forward { 1.0 } else { -1.0 }).cross(along);
            Some((w.dot(axis).atan2(w.dot(over)), left.dot(axis * w.dot(over) - over * w.dot(axis)) > 0.0, w))
        };
        let (Some(x), Some(y)) = (look(a), look(b)) else { continue };
        if x.1 == y.1 { continue; }
        let ((from, p), (to, q)) = if x.1 { ((a, x), (b, y)) } else { ((b, y), (a, x)) };
        let angle = (q.0 - p.0).rem_euclid(std::f64::consts::TAU);
        if !(1e-9..std::f64::consts::TAU - 1e-9).contains(&angle) { continue; }
        // The seam of the surface itself runs where the line does.
        let surface = if wide == 0.0 { SphereSurface::try_new(pos(middle), dir(axis), dir(side), r).ok().map(SolvedSurfaceGeometry::Sphere) } else if lens { spun(middle, axis, center, p.2, q.2, r, angle).map(SolvedSurfaceGeometry::Nurbs) } else { TorusSurface::try_new(pos(middle), dir(axis), dir(side), wide, r).ok().map(SolvedSurfaceGeometry::Torus) };
        let Some(surface) = surface else { continue };
        bands.push(Band { ends: [from.center + side * from.r, to.center + side * to.r], surface, center, axis: over.cross(axis), start: p.2, r, angle, face: i });
    }
    for p in &mut t.points { if let Some(q) = at.get(&p.id) && q.dist(point3(p.position())) > 0.0 && let Some(q) = FinitePoint3::new(pos(*q)) { p.set_position(q); } }
    for e in &mut t.edges { if moved.contains(&e.id) && let Some(c) = e.curve().cloned() { e.carrier = EdgeCarrier::Curve(c); } }
    for c in &mut t.coedges { if moved.contains(&c.edge) { c.pcurves.clear(); c.use_curve = None; } }
    for (n, c) in caps.into_iter().enumerate() { cap(t, n, &c.rim, c.surface, c.center, c.pole, c.side, c.r, c.face); }
    for (n, b) in bands.into_iter().enumerate() { band(t, n, b); }
    for (n, c) in cuts.into_iter().enumerate() { cut(t, n, c); }
}
/// A round face around an axis is opened along a straight line, and its surface begins there too.
fn cut(t: &mut Topology, n: usize, (face, [p, q], side): (usize, [Vec3; 2], Vec3)) -> Option<()> {
    let old = t.surfaces.iter().find(|s| s.id == t.faces[face].surface)?.clone();
    let surface = match old.geometry.solved()? {
        SolvedSurfaceGeometry::Cylinder(s) => SolvedSurfaceGeometry::Cylinder(CylinderSurface::try_new(s.origin().get(), *s.frame().axis().as_raw(), dir(side), s.radius().get()).ok()?),
        SolvedSurfaceGeometry::Cone(s) => SolvedSurfaceGeometry::Cone(ConeSurface::try_new(s.origin().get(), *s.frame().axis().as_raw(), dir(side), s.radius().get(), s.ratio().get(), s.half_angle().get()).ok()?),
        _ => return None,
    };
    let line = LineCurve::try_new(pos(p), dir((q - p).normalized()?)).ok()?;
    crate::slit::slit(t, face, &format!("exchange:cut#{n}"), [p, q], SolvedCurveGeometry::Line(line), [0.0, p.dist(q)])?;
    let id = cadmpeg_ir::ids::SurfaceId::mint(format!("exchange:cut:surface#{n}")).ok()?;
    t.surfaces.push(cadmpeg_ir::geometry::Surface { id: id.clone(), geometry: SurfaceGeometry::Solved(surface), ..old });
    t.faces[face].surface = id;
    Some(())
}

/// An arc around `center`, from the direction `a` to `b`, turned around an axis: exact, and seen from outside of the arc.
fn spun(o: Vec3, axis: Vec3, center: Vec3, a: Vec3, b: Vec3, r: f64, angle: f64) -> Option<NurbsSurface> {
    let half = (angle / 2.0).cos();
    if half < 0.1 { return None; }
    let turn = std::f64::consts::FRAC_1_SQRT_2;
    let row = |(p, w): (Vec3, f64)| {
        let foot = o + axis * (p - o).dot(axis);
        let (x, y) = (p - foot, axis.cross(p - foot));
        [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (-1.0, 0.0), (-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0)].iter().enumerate()
            .map(|(i, (c, s))| Some(WeightedPole3 { point: pos(foot + x * *c + y * *s), weight: NonZeroReal::new(if i % 2 == 1 { w * turn } else { w })? })).collect::<Option<Vec<_>>>()
    };
    let rows = [(center + a * r, 1.0), (center + (a + b).normalized()? * (r / half), half), (center + b * r, 1.0)].into_iter().map(row).collect::<Option<Vec<_>>>()?;
    let around = vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0];
    NurbsSurface::new(NurbsSurfaceAxis::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], false), NurbsSurfaceAxis::new(2, around, false), NurbsPoleGrid::Rational { rows }, false).ok()
}

fn band(t: &mut Topology, n: usize, b: Band) -> Option<()> {
    let circle = CircleCurve::try_new(pos(b.center), dir(b.axis), dir(b.start), b.r).ok()?;
    crate::slit::slit(t, b.face, &format!("exchange:band#{n}"), b.ends, SolvedCurveGeometry::Circle(circle), [0.0, b.angle])?;
    let mut own = t.surfaces.iter().find(|s| s.id == t.faces[b.face].surface)?.clone();
    own.id = cadmpeg_ir::ids::SurfaceId::mint(format!("exchange:band:surface#{n}")).ok()?;
    own.geometry = SurfaceGeometry::Solved(b.surface);
    t.faces[b.face].surface = own.id.clone();
    t.surfaces.push(own);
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

/// The surfaces without a shape. A pulled or turned curve, a coil or an offset is only a rule in the file too, but an exact one
/// that can be written: these count only with `every`.
fn bare(t: &Topology, every: bool) -> HashSet<cadmpeg_ir::ids::SurfaceId> {
    let exact = |g: &SurfaceGeometry| matches!(g, SurfaceGeometry::Procedural { construction, .. } if t.procedural_surfaces.iter().find(|p| p.id == *construction).is_some_and(|p| matches!(p.definition(),
        Rule::LinearSweep(_) | Rule::Extrusion(_) | Rule::AxisRevolution(_) | Rule::Helix { .. } | Rule::ParallelOffset(_) | Rule::Offset(_) | Rule::Subset(_) | Rule::Replica { .. } | Rule::DegenerateTorus { .. } | Rule::CurveBounded { .. } | Rule::Ruled { .. })));
    t.surfaces.iter().filter(|s| s.geometry.solved().is_none() && (every || !exact(&s.geometry))).map(|s| s.id.clone()).collect()
}
/// Whether a face has no shape that could be written.
pub fn holes(t: &Topology, every: bool) -> bool { let b = bare(t, every); t.faces.iter().any(|f| b.contains(&f.surface)) }

/// A ball that rolls around a circle leaves a ring, and one that rolls straight on a cylinder.
fn rolled(t: &mut Topology) {
    let mut found = vec![];
    for (i, f) in t.faces.iter().enumerate() {
        let Some(SurfaceGeometry::Procedural { construction, cache: None }) = t.surfaces.iter().find(|s| s.id == f.surface).map(|s| &s.geometry) else { continue };
        let Some(Rule::Blend(b)) = t.procedural_surfaces.iter().find(|p| p.id == *construction).map(|p| p.definition()) else { continue };
        let (BlendRadiusLaw::Constant { signed_radius }, BlendCrossSection::Circular, Some(spine)) = (b.radius(), b.cross_section(), b.spine()) else { continue };
        let r = signed_radius.get().abs();
        let Some(spine) = t.curves.iter().find(|c| c.id == *spine).and_then(|c| c.geometry.solved()) else { continue };
        let borders: Option<Vec<Vec<Vec3>>> = f.loops.stated().map(|l| {
            let mut all = vec![];
            for c in t.loops.iter().find(|k| k.id == *l)?.coedges() {
                let c = t.coedges.iter().find(|x| x.id == *c)?;
                let e = t.edges.iter().find(|e| e.id == c.edge)?;
                // Of points in a row only these are on the ring, not what lies between them.
                let row = e.curve().and_then(|k| t.curves.iter().find(|q| q.id == *k)).and_then(|k| match k.geometry.solved() { Some(SolvedCurveGeometry::Nurbs(c)) if c.degree() == 1 => along(c, 1), _ => None });
                let mut way = match row { Some(l) => l, None => run(t, e)? };
                if c.sense == Sense::Reversed { way.reverse(); }
                all.extend(way);
            }
            Some(all)
        }).collect();
        let Some(borders) = borders.filter(|b| b.iter().all(|l| l.len() > 2)) else { continue };
        let turned = match spine { SolvedCurveGeometry::Circle(k) => Some(k.clone()), SolvedCurveGeometry::Nurbs(c) => along(c, 4).and_then(|l| circle(&l)), _ => None };
        let straight = || match spine {
            SolvedCurveGeometry::Line(l) => Some((point3(l.origin()), vec3(l.direction().as_raw()))),
            SolvedCurveGeometry::Nurbs(c) => { let l = along(c, 4)?; let (a, d) = (l[0], (*l.last()? - l[0]).normalized()?); l.iter().all(|p| (*p - a).cross(d).norm() < LOOSE).then_some((a, d)) }
            _ => None,
        };
        // The nearest place on the way of the ball.
        let (surface, middle): (_, Box<dyn Fn(Vec3) -> Vec3>) = if let Some(k) = turned {
            let (o, z, x, wide) = (point3(k.center()), vec3(k.frame().axis().as_raw()), vec3(k.frame().reference().as_raw()), k.radius().get());
            let Ok(s) = TorusSurface::try_new(pos(o), dir(z), dir(x), wide, r) else { continue };
            (SolvedSurfaceGeometry::Torus(s), Box::new(move |p| o + (p - o - z * (p - o).dot(z)).normalized().unwrap_or(x) * wide))
        } else if let Some((o, z)) = straight() {
            let Some(s) = square(z).and_then(|x| CylinderSurface::try_new(pos(o), dir(z), dir(x), r).ok()) else { continue };
            (SolvedSurfaceGeometry::Cylinder(s), Box::new(move |p| o + z * (p - o).dot(z)))
        } else { continue };
        // Its borders are only kept as points in a row, which lie a little beside it.
        if borders.iter().flatten().any(|p| (p.dist(middle(*p)) - r).abs() > 0.02 * r) { continue; }
        // The face lies to the left of its borders, looked at from the side it shows.
        let mut left = 0.0;
        for (k, l) in borders.iter().enumerate() {
            let rest = borders.iter().enumerate().find(|(j, _)| *j != k).map(|(_, l)| l);
            let whole = l.iter().fold(Vec3::ZERO, |s, p| s + *p) / l.len() as f64;
            for w in l.windows(2) {
                let to = match rest { Some(o) => o.iter().copied().min_by(|a, b| a.dist(w[0]).total_cmp(&b.dist(w[0]))).unwrap_or(whole), None => whole };
                let (out, d) = (w[0] - middle(w[0]), to - w[0]);
                left += out.cross(w[1] - w[0]).dot(d) / d.norm().max(1e-9);
            }
        }
        // One border alone may go all the way round, and then it does not tell. The ball rolls outside of an edge or inside of a corner.
        let known = (f.sense == Sense::Forward) == (signed_radius.get() < 0.0) && borders.len() == 1;
        found.push((i, surface, if known { f.sense == Sense::Forward } else { left > 0.0 }));
    }
    for (n, (i, surface, out)) in found.into_iter().enumerate() {
        let Ok(id) = cadmpeg_ir::ids::SurfaceId::mint(format!("exchange:rolled:surface#{n}")) else { continue };
        let Some(mut own) = t.surfaces.iter().find(|s| s.id == t.faces[i].surface).cloned() else { continue };
        (own.id, own.geometry) = (id.clone(), SurfaceGeometry::Solved(surface));
        t.surfaces.push(own);
        t.faces[i].surface = id;
        t.faces[i].sense = if out { Sense::Forward } else { Sense::Reversed };
        let l: HashSet<_> = t.faces[i].loops.stated().cloned().collect();
        for c in &mut t.coedges { if l.contains(&c.owner_loop) { c.pcurves.clear(); c.use_curve = None; } }
    }
}
/// Where two rounds meet, the file may only say that the edge is on both. If one is a ring or a cylinder and the edge goes
/// straight across it, that is an arc.
pub fn arcs(t: &mut Topology) {
    let mut found = vec![];
    for (i, e) in t.edges.iter().enumerate() {
        let Some(k) = e.curve() else { continue };
        if t.curves.iter().find(|c| c.id == *k).is_none_or(|c| c.geometry.solved().is_some()) { continue; }
        let Some([a, b]) = e.ends.as_ref().and_then(|n| Some([crate::slit::place(t, &n.start)?, crate::slit::place(t, &n.end)?])) else { continue };
        let arc = t.coedges.iter().filter(|c| c.edge == e.id).find_map(|c| {
            let l = t.loops.iter().find(|l| l.id == c.owner_loop)?;
            let f = t.faces.iter().find(|f| f.id == l.face)?;
            across(t.surfaces.iter().find(|s| s.id == f.surface)?.geometry.solved()?, a, b)
        }).or_else(|| t.coedges.iter().filter(|c| c.edge == e.id).find_map(|c| {
            let l = t.loops.iter().find(|l| l.id == c.owner_loop)?;
            ball(t, &t.faces.iter().find(|f| f.id == l.face)?.surface, a, b)
        }));
        found.extend(arc.map(|a| (i, a)));
    }
    found.extend((0..t.edges.len()).filter_map(|i| Some((i, meridian(t, i)?))));
    for (i, (circle, angle)) in found {
        let (Ok(id), Ok(range)) = (CurveId::mint(format!("exchange:arc:curve#{i}")), ParameterInterval::new([0.0, angle])) else { continue };
        t.curves.push(Curve { id: id.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Circle(circle)), parameter_range: None, source_object: None });
        t.edges[i].carrier = EdgeCarrier::Bounded(id, range);
        let edge = t.edges[i].id.clone();
        for c in t.coedges.iter_mut().filter(|c| c.edge == edge) { c.pcurves.clear(); c.use_curve = None; }
    }
}
/// The seam of a ball that is given as a free curve misses the pole by a hair, and there its way on the face goes wild. As the arc it
/// stands for it meets the pole.
fn meridian(t: &Topology, edge: usize) -> Option<(CircleCurve, f64)> {
    let e = &t.edges[edge];
    let g = t.curves.iter().find(|c| Some(&c.id) == e.curve())?.geometry.solved()?;
    let SolvedCurveGeometry::Nurbs(c) = g else { return None };
    let mut uses = t.coedges.iter().filter(|c| c.edge == e.id);
    let (a, b) = (uses.next()?, uses.next()?);
    if uses.next().is_some() { return None; }
    let face = |c: &cadmpeg_ir::topology::Coedge| t.loops.iter().find(|l| l.id == c.owner_loop).map(|l| &l.face);
    if face(a)? != face(b)? { return None; }
    let f = t.faces.iter().find(|f| Some(&f.id) == face(a))?;
    let SolvedSurfaceGeometry::Sphere(s) = t.surfaces.iter().find(|s| s.id == f.surface)?.geometry.solved()? else { return None };
    let (o, r) = (point3(s.center()), s.radius().get().abs());
    let n = e.ends.as_ref()?;
    let [p, q] = [crate::slit::place(t, &n.start)?, crate::slit::place(t, &n.end)?].map(|p| (p - o).normalized());
    let (p, q) = (p?, q?);
    let z = p.cross(q).normalized()?;
    let rows = crate::spline::Rows::curve(c)?;
    let [k0, k1] = match &e.carrier { EdgeCarrier::Bounded(_, i) => i.endpoints(), _ => rows.ends() };
    let near = |x: Vec3| (x.norm() - r).abs() < 2e-5 && x.dot(z).abs() < 2e-5 && p.cross(x).dot(z) > -2e-5 && x.cross(q).dot(z) > -2e-5;
    if !(0..=24).all(|i| near(rows.at(k0 + (k1 - k0) * f64::from(i) / 24.0, 0) - o)) { return None; }
    Some((CircleCurve::try_new(pos(o), dir(z), dir(p), r).ok()?, p.dot(q).clamp(-1.0, 1.0).acos()))
}
/// Other edges that only say where they run on a face get a curve of their own, through points of it. Else they would be lost
/// where the face gets another surface here.
pub fn sided(ir: &mut CadIr) {
    let mut found = vec![];
    {
        let (index, t) = (ModelIndex::new_model_only(ir), &ir.geometry);
        for (i, e) in t.edges.iter().enumerate() {
            let Some(k) = e.curve() else { continue };
            if t.curves.iter().find(|c| c.id == *k).is_none_or(|c| c.geometry.solved().is_some()) { continue; }
            let Some([a, b]) = e.ends.as_ref().and_then(|n| Some([crate::slit::place(t, &n.start)?, crate::slit::place(t, &n.end)?])) else { continue };
            let at = |x: f64| model_curve_point_by_id(EvaluationAdmission::Standard, &index, k, x).ok().map(point3);
            let made = t.coedges.iter().filter(|c| c.edge == e.id).flat_map(|c| &c.pcurves).filter_map(|p| p.parameter_range.as_ref()).find_map(|r| {
                let [from, to] = r.endpoints();
                let (p, q) = (at(from)?, at(to)?);
                let [from, to] = if p.dist(a) < NEAR && q.dist(b) < NEAR { [from, to] } else if p.dist(b) < NEAR && q.dist(a) < NEAR { [to, from] } else { return None };
                [17, 33, 65, 129].into_iter().find_map(|n| {
                    let step = |i: f64| from + (to - from) * i / (n - 1) as f64;
                    let k = knots(n);
                    let l = through(&k, (0..n).map(|i| at(step(i as f64))).collect::<Option<_>>()?)?;
                    let c = NurbsCurve::from_lanes(3, k.clone(), l.into_iter().map(pos).collect(), None, false).ok()?;
                    // Halfway between its points it has to be right too.
                    (0..n - 1).all(|i| at(step(i as f64 + 0.5)).zip(on(&c, &k, (i as f64 + 0.5) / (n - 1) as f64)).is_some_and(|(p, q)| p.dist(q) < 1e-5)).then_some(c)
                })
            });
            found.extend(made.map(|c| (i, c)));
        }
    }
    let t = &mut ir.geometry;
    for (i, c) in found {
        let (Ok(id), Ok(range)) = (CurveId::mint(format!("exchange:sided:curve#{i}")), ParameterInterval::new([0.0, 1.0])) else { continue };
        t.curves.push(Curve { id: id.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Nurbs(c)), parameter_range: None, source_object: None });
        t.edges[i].carrier = EdgeCarrier::Bounded(id, range);
        let edge = t.edges[i].id.clone();
        for c in t.coedges.iter_mut().filter(|c| c.edge == edge) { c.pcurves.clear(); c.use_curve = None; }
    }
}
/// How far a way goes around an axis.
pub fn turns(way: &[Vec3], o: Vec3, z: Vec3) -> f64 { way.windows(2).map(|w| { let [a, b] = [w[0], w[1]].map(|p| p - o - z * (p - o).dot(z)); a.cross(b).dot(z).atan2(a.dot(b)) }).sum() }
/// The arc across a round that is made by a ball which rolls along two faces: the ball touches a face that is known at one end
/// of the arc, and the other end is on it as well.
fn ball(t: &Topology, s: &cadmpeg_ir::ids::SurfaceId, a: Vec3, b: Vec3) -> Option<(CircleCurve, f64)> {
    let of = |s: &cadmpeg_ir::ids::SurfaceId| t.surfaces.iter().find(|x| x.id == *s).map(|x| &x.geometry);
    let SurfaceGeometry::Procedural { construction, cache: None } = of(s)? else { return None };
    let Rule::Blend(l) = t.procedural_surfaces.iter().find(|p| p.id == *construction)?.definition() else { return None };
    let (BlendRadiusLaw::Constant { signed_radius }, BlendCrossSection::Circular) = (l.radius(), l.cross_section()) else { return None };
    let r = signed_radius.get().abs();
    l.supports().iter().flatten().filter_map(|s| of(&s.surface)?.solved()).find_map(|s| {
        let mut side = crate::meet::Side::of(s);
        [(a, b), (b, a)].into_iter().find_map(|(p, q)| {
            let (at, n) = side.near(p)?;
            if at.dist(p) > LOOSE { return None; }
            let o = [p + n * r, p - n * r].into_iter().find(|o| (o.dist(q) - r).abs() < 1e-3)?;
            let (u, v) = (a - o, b - o);
            let z = u.cross(v);
            let angle = z.norm().atan2(u.dot(v));
            if !(1e-3..3.0).contains(&angle) { return None; }
            Some((CircleCurve::try_new(pos(o), dir(z.normalized()?), dir(u.normalized()?), r).ok()?, angle))
        })
    })
}
/// The arc from one place to another around the tube of a ring, or around a cylinder, and how far it turns: less than half way.
fn across(s: &SolvedSurfaceGeometry, a: Vec3, b: Vec3) -> Option<(CircleCurve, f64)> {
    let (o, r) = match s {
        SolvedSurfaceGeometry::Torus(s) => {
            let (c, z, wide) = (point3(s.center()), vec3(s.frame().axis().as_raw()), s.major_radius().get());
            let out = |p: Vec3| (p - c - z * (p - c).dot(z)).normalized();
            let [x, y] = [out(a)?, out(b)?];
            if x.dist(y) * wide > LOOSE { return None; }
            (c + x * wide, s.minor_radius().get().abs())
        }
        SolvedSurfaceGeometry::Cylinder(s) => {
            let (c, z) = (point3(s.origin()), vec3(s.frame().axis().as_raw()));
            if (b - a).dot(z).abs() > LOOSE { return None; }
            (c + z * (a - c).dot(z), s.radius().get())
        }
        _ => return None,
    };
    let (u, v) = (a - o, b - o);
    if (u.norm() - r).abs() > LOOSE || (v.norm() - r).abs() > LOOSE { return None; }
    let z = u.cross(v);
    let angle = z.norm().atan2(u.dot(v));
    if angle < 1e-3 || angle > 3.0 { return None; }
    Some((CircleCurve::try_new(pos(o), dir(z.normalized()?), dir(u.normalized()?), r).ok()?, angle))
}
/// SolidWorks stores some rounds only as a ball that rolls along two faces. Where that could not be worked out, the face is
/// spanned between its edges, which are known: it meets its neighbours, and in between it is a good guess.
pub fn fill(t: &mut Topology, every: bool) {
    rolled(t);
    let without = bare(t, every);
    let bare: Vec<usize> = (0..t.faces.len()).filter(|i| without.contains(&t.faces[*i].surface)).collect();
    for (n, i) in bare.into_iter().enumerate() {
        let Some((surface, used)) = span(t, i) else { continue };
        let Ok(id) = cadmpeg_ir::ids::SurfaceId::mint(format!("exchange:fill:surface#{n}")) else { continue };
        let Some(mut own) = t.surfaces.iter().find(|s| s.id == t.faces[i].surface).cloned() else { continue };
        own.id = id.clone();
        own.geometry = SurfaceGeometry::Solved(SolvedSurfaceGeometry::Nurbs(surface));
        t.surfaces.push(own);
        t.faces[i].surface = id;
        t.faces[i].sense = Sense::Forward;
        for c in &mut t.coedges { if used.contains(&c.id) { c.pcurves.clear(); c.use_curve = None; } }
    }
}
const LONG: usize = 33;
const SHORT: usize = 17;
/// The surface between the edges of a face with one border, and what runs along that. It looks to where the border turns left.
fn span(t: &Topology, face: usize) -> Option<(NurbsSurface, Vec<CoedgeId>)> {
    let mut borders = t.loops.iter().filter(|l| l.face == t.faces[face].id);
    let (l, None) = (borders.next()?, borders.next()) else { return None };
    let used = l.coedges().to_vec();
    let sides: Vec<Vec<Vec3>> = used.iter().map(|c| {
        let c = t.coedges.iter().find(|q| q.id == *c)?;
        let mut way = run(t, t.edges.iter().find(|e| e.id == c.edge)?)?;
        if c.sense == Sense::Reversed { way.reverse(); }
        Some(way)
    }).collect::<Option<_>>()?;
    if sides.len() < 2 { return None; }
    for k in 0..sides.len() { if sides[k].last()?.dist(*sides[(k + 1) % sides.len()].first()?) > 0.05 { return None; } }
    let sides = four(sides)?;
    let turned = |s: &[Vec3]| { let mut s = s.to_vec(); s.reverse(); s };
    let (low, high) = (even(&sides[0], LONG), even(&turned(&sides[2]), LONG));
    let (left, right) = (even(&turned(&sides[3]), SHORT), even(&sides[1], SHORT));
    let at = |i: usize, j: usize| {
        let (u, v) = (i as f64 / (LONG - 1) as f64, j as f64 / (SHORT - 1) as f64);
        let mix = |a: Vec3, b: Vec3, k: f64| a * (1.0 - k) + b * k;
        mix(low[i], high[i], v) + mix(left[j], right[j], u) - mix(mix(low[0], low[LONG - 1], u), mix(high[0], high[LONG - 1], u), v)
    };
    let (ku, kv) = (knots(LONG), knots(SHORT));
    let rows: Vec<Vec<Vec3>> = (0..LONG).map(|i| through(&kv, (0..SHORT).map(|j| at(i, j)).collect())).collect::<Option<_>>()?;
    let columns: Vec<Vec<Vec3>> = (0..SHORT).map(|j| through(&ku, rows.iter().map(|r| r[j]).collect())).collect::<Option<_>>()?;
    let rows: Vec<Vec<Point3>> = (0..LONG).map(|i| columns.iter().map(|c| pos(c[i])).collect()).collect();
    Some((NurbsSurface::new(NurbsSurfaceAxis::new(3, ku, false), NurbsSurfaceAxis::new(3, kv, false), NurbsPoleGrid::Polynomial { rows }, false).ok()?, used))
}
/// The same border with four sides, two long ones across from each other first.
fn four(mut sides: Vec<Vec<Vec3>>) -> Option<Vec<Vec<Vec3>>> {
    // Four sides: the border goes on straight where two are joined to one, and a corner where there are fewer has no length.
    while sides.len() > 4 {
        let bend = |k: usize| { let (a, b) = (&sides[k], &sides[(k + 1) % sides.len()]); let (u, v) = (a[a.len() - 1] - a[a.len() - 2], b[1] - b[0]); u.cross(v).norm().atan2(u.dot(v)) };
        let k = (0..sides.len()).min_by(|a, b| bend(*a).total_cmp(&bend(*b)))?;
        let next = sides[(k + 1) % sides.len()].clone();
        sides[k].extend(next.into_iter().skip(1));
        let gone = (k + 1) % sides.len();
        sides.remove(gone);
    }
    let long = |s: &[Vec3]| s.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>();
    match sides.len() {
        3 => { let k = (0..3).min_by(|a, b| long(&sides[*a]).total_cmp(&long(&sides[*b])))?; let tip = sides[(k + 1) % 3].last().copied()?; sides.insert((k + 1) % 3 + 1, vec![tip; 2]); }
        2 => { let (a, b) = (*sides[0].last()?, *sides[1].last()?); sides.insert(1, vec![a; 2]); sides.push(vec![b; 2]); }
        _ => {}
    }
    if long(&sides[0]) + long(&sides[2]) < long(&sides[1]) + long(&sides[3]) { sides.rotate_left(1); }
    Some(sides)
}
/// Points along an edge, from its start to its end.
pub fn run(t: &Topology, e: &Edge) -> Option<Vec<Vec3>> {
    let end = |v: &VertexId| { let v = t.vertices.iter().find(|q| q.id == *v)?; t.points.iter().find(|p| p.id == v.point).map(|p| point3(p.position())) };
    let straight = || { let n = e.ends.as_ref()?; Some(vec![end(&n.start)?, end(&n.end)?]) };
    let Some(curve) = e.curve().and_then(|c| t.curves.iter().find(|q| q.id == *c)) else { return straight() };
    let range = match &e.carrier { EdgeCarrier::Bounded(_, r) => Some(r.endpoints()), _ => None };
    let g = curve.geometry.solved()?;
    let c = match (g, range) { (_, Some(r)) => g.to_nurbs(r, 64).ok()?, (SolvedCurveGeometry::Nurbs(c), None) => c.clone(), (SolvedCurveGeometry::Circle(_), None) => g.to_nurbs([0.0, std::f64::consts::TAU], 64).ok()?, _ => return straight() };
    let k = c.knots().to_vec();
    let (lo, hi) = (*k.get(c.degree() as usize)?, *k.get(k.len().checked_sub(c.degree() as usize + 1)?)?);
    let n = (4 * k.len()).clamp(64, 2000);
    (0..=n).map(|i| on(&c, &k, lo + (hi - lo) * i as f64 / n as f64)).collect()
}
/// The point of a curve at `t`.
pub fn on(c: &NurbsCurve, k: &[f64], t: f64) -> Option<Vec3> {
    let p = c.degree() as usize;
    let poles = c.pole_rows();
    let weights = c.weights();
    let s = (p..k.len() - p - 1).rev().find(|i| k[*i] <= t).unwrap_or(p);
    let mut d: Vec<(Vec3, f64)> = (0..=p).map(|j| { let i = j + s - p; let w = weights.as_ref().map_or(1.0, |w| w[i].get()); Some((point3(poles.point_at(i)?) * w, w)) }).collect::<Option<_>>()?;
    for r in 1..=p { for j in (r..=p).rev() {
        let (a, b) = (k[j + s - p], k[j + 1 + s - r]);
        let f = if b > a { (t - a) / (b - a) } else { 0.0 };
        d[j] = (d[j - 1].0 * (1.0 - f) + d[j].0 * f, d[j - 1].1 * (1.0 - f) + d[j].1 * f);
    } }
    Some(d[p].0 / d[p].1)
}
/// So many points at equal distances along a line.
fn even(l: &[Vec3], n: usize) -> Vec<Vec3> {
    let mut far = vec![0.0];
    for w in l.windows(2) { far.push(far[far.len() - 1] + w[0].dist(w[1])); }
    let all = far[far.len() - 1];
    (0..n).map(|i| {
        let d = all * i as f64 / (n - 1) as f64;
        let k = far.partition_point(|f| *f < d).clamp(1, l.len() - 1);
        let f = if far[k] > far[k - 1] { ((d - far[k - 1]) / (far[k] - far[k - 1])).clamp(0.0, 1.0) } else { 0.0 };
        l[k - 1] * (1.0 - f) + l[k] * f
    }).collect()
}
/// The knots of a cubic curve through `n` points at equal steps from 0 to 1.
pub fn knots(n: usize) -> Vec<f64> {
    let mut k = vec![0.0; 4];
    k.extend((2..n - 2).map(|i| i as f64 / (n - 1) as f64));
    k.extend([1.0; 4]);
    k
}
/// The poles of the cubic curve that goes through these points at equal steps.
pub fn through(k: &[f64], mut p: Vec<Vec3>) -> Option<Vec<Vec3>> {
    let n = p.len();
    let mut m: Vec<Vec<f64>> = (0..n).map(|i| {
        let t = i as f64 / (n - 1) as f64;
        let s = (3..n).rev().find(|i| k[*i] <= t).unwrap_or(3);
        let mut b = [1.0, 0.0, 0.0, 0.0];
        for r in 1..=3 { let mut kept = 0.0; for j in 0..r { let (hi, lo) = (k[s + j + 1] - t, t - k[s + 1 + j - r]); let v = b[j] / (hi + lo); b[j] = kept + hi * v; kept = lo * v; } b[r] = kept; }
        let mut row = vec![0.0; n];
        row[s - 3..=s].copy_from_slice(&b);
        row
    }).collect();
    for i in 0..n {
        let best = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        if m[best][i].abs() < 1e-12 { return None; }
        m.swap(i, best);
        p.swap(i, best);
        let lead = m[i].clone();
        for r in i + 1..n { let f = m[r][i] / lead[i]; if f != 0.0 { for c in i..n { m[r][c] -= f * lead[c]; } p[r] = p[r] - p[i] * f; } }
    }
    for i in (0..n).rev() { for c in i + 1..n { p[i] = p[i] - p[c] * m[i][c]; } p[i] = p[i] / m[i][i]; }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_border_gets_four_sides() {
        let corner = |n: usize, k: usize| { let w = std::f64::consts::TAU * (k % n) as f64 / n as f64; Vec3::new(3.0 * w.cos(), w.sin(), 0.0) };
        for n in 2..=7 { for first in 0..n {
            let sides: Vec<Vec<Vec3>> = (first..first + n).map(|k| { let (a, b) = (corner(n, k), corner(n, k + 1)); vec![a, (a + b) * 0.5 + Vec3::new(0.0, 0.0, 0.1), b] }).collect();
            let r = four(sides).unwrap();
            assert_eq!(r.len(), 4, "{n} sides from {first}");
            for k in 0..4 { assert!(r[k][r[k].len() - 1].dist(r[(k + 1) % 4][0]) < 1e-12, "{n} sides from {first}, corner {k}"); }
        } }
    }
    /// A flat face without a surface comes back as the same solid.
    #[test]
    fn a_missing_face_is_filled() {
        let f = std::fs::read(format!("{}/tests/data/sldprt/cut_two_dir_unequal.SLDPRT", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let (_, d) = crate::decode(&f).unwrap();
        let mut t = d.ir().geometry.clone();
        let solids = crate::solid::Solids::default();
        let volume = |t: &Topology| { let ids: Vec<_> = t.bodies.iter().map(|b| b.id.clone()).collect(); let (good, lost, _) = solids.read(t, &ids); assert!(lost.is_empty(), "{lost:?}"); crate::solid::Measure::of(&good[0].body).unwrap().volume };
        let whole = volume(&t);
        let i = (0..t.faces.len()).find(|i| t.loops.iter().filter(|l| l.face == t.faces[*i].id).map(|l| l.coedges().len()).eq([4])).unwrap();
        let s = t.faces[i].surface.clone();
        for q in &mut t.surfaces { if q.id == s { q.geometry = SurfaceGeometry::Procedural { construction: cadmpeg_ir::ids::ProceduralSurfaceId::mint("test:model:surface#1".to_string()).unwrap(), cache: None }; } }
        assert!(holes(&t, false));
        fill(&mut t, false);
        assert!(!holes(&t, false) && (volume(&t) - whole).abs() < 1e-6 * whole);
    }
    #[test]
    fn points_in_a_row_are_a_circle() {
        let l = |n: usize, k: f64, up: f64| (0..=n).map(|i| { let w = std::f64::consts::TAU * i as f64 / n as f64; Vec3::new(3.0 + 2.0 * w.cos(), k * w.sin(), up * w.sin()) }).collect::<Vec<_>>();
        let c = circle(&l(20, -2.0, 0.0)).unwrap();
        assert!(point3(c.center()).dist(Vec3::new(3.0, 0.0, 0.0)) < 1e-9 && (c.radius().get() - 2.0).abs() < 1e-9 && vec3(c.frame().axis().as_raw()).z < -0.999);
        assert!(circle(&l(20, 1.9, 0.0)).is_none() && circle(&l(20, 2.0, 0.1)).is_none() && circle(&l(5, 2.0, 0.0)).is_none() && circle(&l(20, 2.0, 0.0)[..15]).is_none());
    }
    #[test]
    fn a_curve_goes_through_its_points() {
        let l: Vec<Vec3> = (0..17).map(|i| { let a = f64::from(i) / 16.0; Vec3::new(a.cos(), a.sin(), a) }).collect();
        let k = knots(17);
        let c = NurbsCurve::new(3, k.clone(), cadmpeg_ir::geometry::nurbs::NurbsPoles::Polynomial { points: through(&k, l.clone()).unwrap().into_iter().map(pos).collect() }, false).unwrap();
        for (i, p) in l.iter().enumerate() { assert!(on(&c, &k, i as f64 / 16.0).unwrap().dist(*p) < 1e-12); }
        assert!((on(&c, &k, 0.53).unwrap().z - 0.53).abs() < 1e-9);
    }

    /// Straight across a ring the edge is an arc of its tube, and along the ring it is not.
    #[test]
    fn across_a_ring_is_an_arc() {
        let ring = SolvedSurfaceGeometry::Torus(TorusSurface::try_new(pos(Vec3::ZERO), dir(Vec3::Z), dir(Vec3::X), 5.0, 1.0).unwrap());
        let (c, angle) = across(&ring, Vec3::new(0.0, 6.0, 0.0), Vec3::new(0.0, 5.0, 1.0)).unwrap();
        assert!((angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12 && point3(c.center()).dist(Vec3::new(0.0, 5.0, 0.0)) < 1e-12 && (c.radius().get() - 1.0).abs() < 1e-12);
        assert!(across(&ring, Vec3::new(0.0, 6.0, 0.0), Vec3::new(5.0, 0.0, 1.0)).is_none());
    }

    /// Lines turned around an axis, and which way they look.
    #[test]
    fn a_turned_line_is_what_it_is() {
        let v = Vec3::new;
        let (g, out) = spun_line(v(3.0, 0.0, 1.0), v(3.0, 0.0, 5.0), Vec3::ZERO, Vec3::Z).unwrap();
        assert!(matches!(g, SolvedSurfaceGeometry::Cylinder(c) if c.radius().get() == 3.0) && out);
        // It narrows upwards, so the cone begins at the top and opens downwards.
        let (g, out) = spun_line(v(3.0, 0.0, 5.0), v(4.0, 0.0, 4.0), Vec3::ZERO, Vec3::Z).unwrap();
        assert!(matches!(g, SolvedSurfaceGeometry::Cone(c) if c.radius().get() == 3.0 && c.frame().axis().as_raw().z < 0.0 && (c.half_angle().get() - std::f64::consts::FRAC_PI_4).abs() < 1e-12) && !out);
        // Its tip lies between the ends.
        let (g, _) = spun_line(v(2.0, 0.0, 2.0), v(-3.0, 0.0, -3.0), Vec3::ZERO, Vec3::Z).unwrap();
        assert!(matches!(g, SolvedSurfaceGeometry::Cone(c) if c.radius().get() == 0.0 && c.origin().get().z.abs() < 1e-12));
        assert!(matches!(spun_line(v(1.0, 0.0, 2.0), v(3.0, 0.0, 2.0), Vec3::ZERO, Vec3::Z).unwrap().0, SolvedSurfaceGeometry::Plane(_)));
        assert!(spun_line(v(1.0, 0.0, 2.0), v(1.0, 3.0, 4.0), Vec3::ZERO, Vec3::Z).is_none());
    }
}

//! A round face between two borders that has no seam gets one: a line across, which the face then has on both sides. Where a
//! border has no corner at that place, its edge is divided there, in the face next to it too.
use crate::sketch::{point3, vec3};
use crate::spline::{self, Rows};
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::geometry::analytic::{CircleCurve, LineCurve};
use cadmpeg_ir::geometry::procedural_surfaces::ProceduralSurfaceDefinition as Rule;
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry, SolvedSurfaceGeometry, SurfaceGeometry};
use cadmpeg_ir::ids::{CoedgeId, CurveId, EdgeId, LoopId, PointId, VertexId};
use cadmpeg_ir::math::{Point3, Vector3};
use cadmpeg_ir::scalar::{FinitePoint3, ParameterInterval};
use cadmpeg_ir::topology::{Coedge, Edge, EdgeCarrier, EdgeEnds, FaceLoops, LoopBoundary, Point, Sense, Vertex};
use kern_math::Vec3;
use std::f64::consts::TAU;

const NEAR: f64 = 1e-6;
/// `exchange:band#3` and `edge` make `exchange:band:edge#3`: a name has three words, and its number at the end.
fn called(name: &str, part: &str) -> String { let (a, n) = name.split_once('#').unwrap_or((name, "0")); format!("{a}{}{part}#{n}", if a.matches(':').count() > 1 { '-' } else { ':' }) }
fn pos(v: Vec3) -> Point3 { Point3 { x: v.x, y: v.y, z: v.z } }

pub fn place(t: &Topology, v: &VertexId) -> Option<Vec3> { let p = &t.vertices.iter().find(|x| x.id == *v)?.point; t.points.iter().find(|x| x.id == *p).map(|p| point3(p.position())) }
/// The corner where a walk along the border enters this edge.
pub fn enters(t: &Topology, c: &CoedgeId) -> Option<VertexId> {
    let c = t.coedges.iter().find(|x| x.id == *c)?;
    let n = t.edges.iter().find(|e| e.id == c.edge)?.ends.as_ref()?;
    Some(if c.sense == Sense::Forward { n.start.clone() } else { n.end.clone() })
}

/// The border from the corner at `at` on and back to it, and that corner.
fn ring(t: &mut Topology, l: &LoopId, at: Vec3, name: &str) -> Option<(Vec<CoedgeId>, VertexId)> {
    let find = |t: &Topology| -> Option<(Vec<CoedgeId>, VertexId)> {
        let mut r = t.loops.iter().find(|x| x.id == *l)?.coedges().to_vec();
        let (i, v) = r.iter().enumerate().find_map(|(i, c)| { let v = enters(t, c)?; (place(t, &v)?.dist(at) < NEAR).then_some((i, v)) })?;
        r.rotate_left(i);
        Some((r, v))
    };
    find(t).or_else(|| { divide(t, l, at, name)?; find(t) })
}

/// The numbers of an edge on its closed spline, and that of a place on it. Past `way` the place may be anywhere.
fn numbers(t: &Topology, e: &Edge, at: Vec3, way: Option<Vec3>) -> Option<([f64; 3], Vec3)> {
    let SolvedCurveGeometry::Nurbs(c) = t.curves.iter().find(|x| Some(&x.id) == e.curve())?.geometry.solved()? else { return None };
    let (r, n) = (Rows::curve(c)?, e.ends.as_ref()?);
    let [a, b] = match &e.carrier { EdgeCarrier::Bounded(_, r) => r.endpoints(), _ if n.start == n.end => r.ends(), _ => return None };
    let m = r.find(at, 0, way, if way.is_some() { spline::WIDE } else { spline::NEAR })?;
    let gap = 1e-6 * (b - a);
    (m > a + gap && m < b - gap).then(|| ([a, m, b], r.at(m, 0)))
}
/// The place on a border that lies across from another one.
fn across(t: &Topology, l: &[CoedgeId], p: Vec3, way: Vec3) -> Option<Vec3> {
    l.iter().find_map(|c| { let e = &t.coedges.iter().find(|x| x.id == *c)?.edge; Some(numbers(t, t.edges.iter().find(|x| x.id == *e)?, p, Some(way))?.1) })
}
/// Puts a corner on the circle or closed spline of a border where it has none.
fn divide(t: &mut Topology, l: &LoopId, at: Vec3, name: &str) -> Option<()> {
    let own = t.loops.iter().find(|x| x.id == *l)?.coedges().to_vec();
    let (e, curve, [a, m, b]) = own.iter().find_map(|c| {
        let e = &t.coedges.iter().find(|x| x.id == *c)?.edge;
        let e = t.edges.iter().find(|x| x.id == *e)?;
        let (k, n) = (e.curve()?, e.ends.as_ref()?);
        if let Some((r, _)) = numbers(t, e, at, None) { return Some((e.clone(), k.clone(), r)); }
        let SolvedCurveGeometry::Circle(g) = t.curves.iter().find(|x| x.id == *k)?.geometry.solved()? else { return None };
        let (o, z, x) = (point3(g.center()), vec3(g.frame().axis().as_raw()), vec3(g.frame().reference().as_raw()));
        let turn = |p: Vec3| (p - o).dot(z.cross(x)).atan2((p - o).dot(x));
        let r = at - o;
        if (r.norm() - g.radius().get()).abs() > NEAR || r.dot(z).abs() > NEAR { return None; }
        let from = turn(place(t, &n.start)?);
        let after = |w: f64| from + (w - from).rem_euclid(TAU);
        let to = if n.start == n.end { from + TAU } else { after(turn(place(t, &n.end)?)) };
        let here = after(turn(at));
        (here > from + 1e-9 && here < to - 1e-9).then(|| (e.clone(), k.clone(), [from, here, to]))
    })?;
    let (point, vertex, new) = (PointId::mint(called(name, "point")).ok()?, VertexId::mint(called(name, "vertex")).ok()?, EdgeId::mint(called(name, "edge")).ok()?);
    let ends = e.ends.clone()?;
    let (first, second) = (ParameterInterval::new([a, m]).ok()?, ParameterInterval::new([m, b]).ok()?);
    let uses: Vec<Coedge> = t.coedges.iter().filter(|c| c.edge == e.id).cloned().collect();
    let other: Vec<CoedgeId> = (0..uses.len()).map(|i| CoedgeId::mint(called(name, &format!("use{i}"))).ok()).collect::<Option<_>>()?;
    let mut rings = vec![];
    for (c, o) in uses.iter().zip(&other) {
        let r = rings.iter().position(|(l, _)| *l == c.owner_loop).unwrap_or_else(|| { rings.push((c.owner_loop.clone(), t.loops.iter().find(|x| x.id == c.owner_loop).map_or(vec![], |l| l.coedges().to_vec()))); rings.len() - 1 });
        let r = &mut rings[r].1;
        let i = r.iter().position(|x| *x == c.id)?;
        r.insert(if c.sense == Sense::Forward { i + 1 } else { i }, o.clone());
    }
    for (l, r) in rings { t.loops.iter_mut().find(|x| x.id == l)?.replace_ring(r, vec![]).ok()?; }
    t.points.push(Point::new(point.clone(), FinitePoint3::new(pos(at))?, None));
    t.vertices.push(Vertex { id: vertex.clone(), point, tolerance: None });
    let old = t.edges.iter_mut().find(|x| x.id == e.id)?;
    (old.carrier, old.ends) = (EdgeCarrier::Bounded(curve.clone(), first), Some(EdgeEnds::new(ends.start, vertex.clone())));
    t.edges.push(Edge { id: new.clone(), carrier: EdgeCarrier::Bounded(curve, second), ends: Some(EdgeEnds::new(vertex, ends.end)), tolerance: e.tolerance });
    for (i, c) in uses.iter().enumerate() {
        let next = uses.iter().position(|x| x.id == c.radial_next).unwrap_or(i);
        t.coedges.push(Coedge { id: other[i].clone(), owner_loop: c.owner_loop.clone(), edge: new.clone(), radial_next: other[next].clone(), sense: c.sense, pcurves: vec![], use_curve: None });
    }
    for c in &mut t.coedges { if c.edge == e.id { c.pcurves.clear(); c.use_curve = None; } }
    Some(())
}

/// The seam of a face from one place on its border to one on its other border, or to the tip where that is only a point.
pub fn slit(t: &mut Topology, face: usize, name: &str, [from, to]: [Vec3; 2], curve: SolvedCurveGeometry, range: [f64; 2]) -> Option<()> {
    let own: Vec<LoopId> = t.faces[face].loops.stated().cloned().collect();
    let tip = |l: &LoopId| t.loops.iter().find(|k| k.id == *l).and_then(|k| match &k.boundary { LoopBoundary::Vertex { vertex, .. } => Some(vertex.clone()), LoopBoundary::Ring(_) => None });
    // Beside its two borders the face may have holes.
    let on = |t: &Topology, l: &LoopId, p: Vec3| t.loops.iter().find(|k| k.id == *l).is_some_and(|k| k.coedges().iter().any(|c| near(t, c, p)));
    let [x, y] = match &own[..] { [x, y] => [x, y], l => [l.iter().find(|l| on(t, l, from))?, l.iter().find(|l| on(t, l, to))?] };
    if x == y { return None; }
    let (tips, id) = ([tip(x), tip(y)], CurveId::mint(called(name, "curve")).ok()?);
    let (edge, there, back) = (EdgeId::mint(called(name, "edge")).ok()?, CoedgeId::mint(called(name, "there")).ok()?, CoedgeId::mint(called(name, "back")).ok()?);
    let range = ParameterInterval::new(range).ok()?;
    // Which of the two borders has the first place is not known.
    let (keep, gone, end) = match tips { [None, Some(v)] => (x, y, Some(v)), [Some(v), None] => (y, x, Some(v)), [None, None] if on(t, x, from) && on(t, y, to) => (x, y, None), [None, None] if on(t, y, from) && on(t, x, to) => (y, x, None), _ => return None };
    let (mut r, a) = ring(t, keep, from, &called(name, "from"))?;
    let (more, b) = match end { Some(v) => (vec![], v), None => ring(t, gone, to, &called(name, "to"))? };
    r.push(there.clone());
    r.extend(more.iter().cloned());
    r.push(back.clone());
    t.loops.iter_mut().find(|l| l.id == *keep)?.replace_ring(r.clone(), vec![]).ok()?;
    t.loops.retain(|l| l.id != *gone);
    t.faces[face].loops = FaceLoops::unspecified(own.iter().filter(|l| *l != gone).cloned().collect());
    t.curves.push(Curve { id: id.clone(), geometry: CurveGeometry::Solved(curve), parameter_range: None, source_object: None });
    t.edges.push(Edge { id: edge.clone(), carrier: EdgeCarrier::Bounded(id, range), ends: Some(EdgeEnds::new(a, b)), tolerance: None });
    for c in &mut t.coedges { if r.contains(&c.id) { c.owner_loop = keep.clone(); c.pcurves.clear(); c.use_curve = None; } }
    for (id, other, sense) in [(there.clone(), back.clone(), Sense::Forward), (back, there, Sense::Reversed)] { t.coedges.push(Coedge { id, owner_loop: keep.clone(), edge: edge.clone(), radial_next: other, sense, pcurves: vec![], use_curve: None }); }
    Some(())
}
/// Whether an edge of a border goes through a place, as far as that is a corner or on its circle.
fn near(t: &Topology, c: &CoedgeId, p: Vec3) -> bool {
    if enters(t, c).and_then(|v| place(t, &v)).is_some_and(|q| q.dist(p) < NEAR) { return true; }
    let e = t.coedges.iter().find(|x| x.id == *c).and_then(|c| t.edges.iter().find(|e| e.id == c.edge));
    if e.and_then(|e| numbers(t, e, p, None)).is_some() { return true; }
    let k = e.and_then(|e| e.curve()).and_then(|k| t.curves.iter().find(|x| x.id == *k)).and_then(|k| k.geometry.solved());
    matches!(k, Some(SolvedCurveGeometry::Circle(g)) if { let r = p - point3(g.center()); (r.norm() - g.radius().get()).abs() < NEAR && r.dot(vec3(g.frame().axis().as_raw())).abs() < NEAR })
}

/// The line of a closed spline surface from a corner on one of its rims to the other rim.
fn over(t: &Topology, g: &SurfaceGeometry, rings: [&[CoedgeId]; 2]) -> Option<([Vec3; 2], SolvedCurveGeometry, [f64; 2])> {
    let Some(SolvedSurfaceGeometry::Nurbs(s)) = g.solved() else { return None };
    let (u, v) = (Rows::surface(s, false), Rows::surface(s, true));
    let corners = |r: usize| rings[r].iter().filter_map(|c| enters(t, c).and_then(|v| place(t, &v))).collect::<Vec<_>>();
    let all = [corners(0), corners(1)];
    [(&u, &v), (&v, &u)].into_iter().find_map(|(own, other)| {
        let own = own.closed()?;
        let last = own.width() - 1;
        (0..2).find_map(|r| all[r].iter().find_map(|p| [0, last].into_iter().find_map(|lane| {
            let at = own.find(*p, lane, None, spline::NEAR)?;
            let far = own.at(at, last - lane);
            let q = all[1 - r].iter().find(|q| q.dist(far) < spline::NEAR).copied().or_else(|| rings[1 - r].iter().any(|c| near(t, c, far)).then_some(far))?;
            (p.dist(q) > NEAR).then_some(())?;
            Some((if lane == 0 { [*p, q] } else { [q, *p] }, SolvedCurveGeometry::Nurbs(own.line(other, at)?), other.ends()))
        })))
    })
}

/// The way a closed curve was pulled, of the surface that this left: as a rule, or as a spline between two equal rims.
fn pulled(t: &Topology, g: &SurfaceGeometry) -> Option<Vec3> {
    if let SurfaceGeometry::Procedural { construction, .. } = g {
        return match t.procedural_surfaces.iter().find(|p| p.id == *construction)?.definition() { Rule::LinearSweep(p) => vec3(&p.direction().get()).normalized(), Rule::Extrusion(p) => vec3(p.direction().as_raw()).normalized(), _ => None };
    }
    let Some(SolvedSurfaceGeometry::Nurbs(s)) = g.solved() else { return None };
    let (u, v) = (Rows::surface(s, false), Rows::surface(s, true));
    // Pulled is what has two equal rims, and closed is what meets itself the other way.
    if v.width() > 2 && v.straight() && u.closed().is_some() { v.way() } else if u.width() > 2 && u.straight() && v.closed().is_some() { u.way() } else { None }
}

/// The tip of a cone whose border has several edges, the pole of a ball, and a pulled closed curve: the line there is straight.
pub fn lines(t: &mut Topology) {
    let mut jobs: Vec<(usize, [Vec3; 2], Option<Vec3>)> = vec![];
    let mut bent = vec![];
    for (i, f) in t.faces.iter().enumerate() {
        let mut l = f.loops.stated();
        let (Some(x), Some(y), None) = (l.next(), l.next(), l.next()) else { continue };
        let Some(s) = t.surfaces.iter().find(|s| s.id == f.surface) else { continue };
        let (Some(x), Some(y)) = (t.loops.iter().find(|k| k.id == *x), t.loops.iter().find(|k| k.id == *y)) else { continue };
        let mut middle = None;
        let first = |c: &[CoedgeId]| enters(t, c.first()?).and_then(|v| place(t, &v));
        let line = match (&s.geometry, &x.boundary, &y.boundary) {
            (g, LoopBoundary::Vertex { vertex, .. }, LoopBoundary::Ring(r)) | (g, LoopBoundary::Ring(r), LoopBoundary::Vertex { vertex, .. }) if matches!(g.solved(), Some(SolvedSurfaceGeometry::Cone(_))) && r.coedges().len() > 1 => first(r.coedges()).zip(place(t, vertex)),
            // On a ball the line to its pole is a part of a circle.
            (g, LoopBoundary::Ring(r), LoopBoundary::Vertex { vertex, .. }) if let Some(SolvedSurfaceGeometry::Sphere(b)) = g.solved() => {
                let (o, z) = (point3(b.center()), vec3(b.frame().axis().as_raw()));
                middle = Some(o);
                place(t, vertex).filter(|q| ((*q - o).cross(z)).norm() < NEAR).and_then(|q| Some((seen(t, r.coedges(), o, (q - o).normalized()?)?, q)))
            }
            (g, LoopBoundary::Ring(a), LoopBoundary::Ring(b)) => pulled(t, g).and_then(|d| {
                // Any two corners that lie on one line of the pulling will do, or else one and the place across from it.
                let (r, s) = (a.coedges(), b.coedges());
                let all = |c: &[CoedgeId]| c.iter().filter_map(|c| enters(t, c).and_then(|v| place(t, &v))).collect::<Vec<_>>();
                let (a, b) = (all(r), all(s));
                a.iter().find_map(|p| b.iter().find(|q| (**q - *p).cross(d).norm() < NEAR).map(|q| (*p, *q)))
                    .or_else(|| a.iter().find_map(|p| across(t, s, *p, d).map(|q| (*p, q))))
                    .or_else(|| b.iter().find_map(|q| across(t, r, *q, d).map(|p| (p, *q))))
            }),
            _ => None,
        };
        if let (None, LoopBoundary::Ring(a), LoopBoundary::Ring(b)) = (&line, &x.boundary, &y.boundary) { bent.extend(over(t, &s.geometry, [a.coedges(), b.coedges()]).map(|l| (i, l))); }
        if let Some((p, q)) = line.filter(|(p, q)| p.dist(*q) > NEAR) { jobs.push((i, [p, q], middle)); }
    }
    for (n, (i, (ends, curve, range))) in bent.into_iter().enumerate() { let _ = slit(t, i, &format!("exchange:over#{n}"), ends, curve, range); }
    for (n, (i, [p, q], middle)) in jobs.into_iter().enumerate() {
        let _ = straight(t, i, n, p, q, middle);
    }
}
/// A place on the border of a ball from where the way to the pole crosses no other part of the border.
fn seen(t: &Topology, l: &[CoedgeId], o: Vec3, pole: Vec3) -> Option<Vec3> {
    let x = pole.cross(if pole.x.abs() < 0.6 { Vec3::X } else { Vec3::Y }).normalized()?;
    let y = pole.cross(x);
    // How far around the pole, and how far from it.
    let polar = |p: Vec3| { let w = p - o; (w.dot(y).atan2(w.dot(x)), w.cross(pole).norm().atan2(w.dot(pole))) };
    let mut ask = vec![];
    let mut all: Vec<Vec3> = vec![];
    for c in l {
        let c = t.coedges.iter().find(|x| x.id == *c)?;
        let e = t.edges.iter().find(|e| e.id == c.edge)?;
        let (n, k) = (e.ends.as_ref()?, t.curves.iter().find(|k| Some(&k.id) == e.curve())?);
        let (a, b) = (place(t, &n.start)?, place(t, &n.end)?);
        ask.push(a);
        let mut run = match k.geometry.solved()? {
            SolvedCurveGeometry::Circle(g) => {
                let (m, z) = (point3(g.center()), vec3(g.frame().axis().as_raw()));
                let (u, v) = (a - m, z.cross(a - m));
                let turn = (b - m).dot(v).atan2((b - m).dot(u)).rem_euclid(TAU);
                let turn = if n.start == n.end || turn < 1e-9 { TAU } else { turn };
                let at = |f: f64| m + u * (turn * f).cos() + v * (turn * f).sin();
                ask.push(at(0.5));
                (0..=32).map(|i| at(f64::from(i) / 32.0)).collect::<Vec<_>>()
            }
            SolvedCurveGeometry::Nurbs(c) => crate::mend::along(c, 8)?,
            _ => return None,
        };
        if c.sense == Sense::Reversed { run.reverse(); }
        all.extend(run);
    }
    ask.into_iter().find(|p| {
        let (w, far) = polar(*p);
        let off = |a: f64| (a - w + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
        far > 1e-6 && (0..all.len()).all(|i| {
            let (a, b) = (polar(all[i]), polar(all[(i + 1) % all.len()]));
            let (x, y) = (off(a.0), off(b.0));
            // Crosses this way, and nearer to the pole.
            x * y > 0.0 || (x - y).abs() > TAU / 2.0 || x == y || a.1 + (b.1 - a.1) * x / (x - y) > far - 1e-3
        })
    })
}
fn straight(t: &mut Topology, face: usize, n: usize, p: Vec3, q: Vec3, middle: Option<Vec3>) -> Option<()> {
    let dir = |v: Vec3| Vector3 { x: v.x, y: v.y, z: v.z };
    let (curve, long) = match middle {
        None => (SolvedCurveGeometry::Line(LineCurve::try_new(pos(p), dir((q - p).normalized()?)).ok()?), p.dist(q)),
        Some(o) => {
            let (a, b) = (p - o, q - o);
            (SolvedCurveGeometry::Circle(CircleCurve::try_new(pos(o), dir(a.cross(b).normalized()?), dir(a.normalized()?), a.norm()).ok()?), a.cross(b).norm().atan2(a.dot(b)))
        }
    };
    slit(t, face, &format!("exchange:line#{n}"), [p, q], curve, [0.0, long])
}

#[cfg(test)]
pub mod tests {
    use crate::solid::{Measure, Solids};
    use cadmpeg_ir::{Codec, DecodeOptions, brep::Topology};
    use kern_occt::Occt;
    use kern_script::Kernel;
    use std::f64::consts::PI;

    #[track_caller]
    pub fn sound(t: &Topology) -> f64 {
        let solids = Solids::default();
        let ids: Vec<_> = t.bodies.iter().map(|b| b.id.clone()).collect();
        let (good, lost, _) = solids.read(t, &ids);
        assert!(lost.is_empty() && good.len() == 1, "{lost:?}");
        assert_eq!(Occt.check(&good[0].body).unwrap(), Vec::<String>::new());
        assert_eq!(solids.flaws(&good), None);
        Measure::of(&good[0].body).unwrap().volume
    }
    fn file(n: &str) -> Topology { crate::decode(&std::fs::read(format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap().1.ir().geometry.clone() }

    /// A solid 3 wide on a flat base, whose rim has two edges. STEP numbers from 100 on are free for its round face.
    pub fn cap(round: &str, rims: &str, tip: Option<f64>) -> Topology {
        let step = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;
#1=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));\n#2=(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.));\n#3=(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT());
#4=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-6),#1,'distance_accuracy_value','');\n#5=(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#4)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#1,#2,#3)) REPRESENTATION_CONTEXT('',''));
#6=CARTESIAN_POINT('',(0.,0.,0.));\n#7=DIRECTION('',(0.,0.,1.));\n#8=DIRECTION('',(1.,0.,0.));\n#9=DIRECTION('',(0.,0.,-1.));\n#10=AXIS2_PLACEMENT_3D('',#6,#7,#8);\n#11=AXIS2_PLACEMENT_3D('',#6,#9,#8);
#12=CARTESIAN_POINT('',(3.,0.,0.));\n#13=CARTESIAN_POINT('',(-3.,0.,0.));\n#14=CARTESIAN_POINT('',(0.,0.,TIP));\n#15=VERTEX_POINT('',#12);\n#16=VERTEX_POINT('',#13);\n#17=VERTEX_POINT('',#14);
RIMS\n#19=EDGE_CURVE('',#15,#16,#18,.T.);\n#20=EDGE_CURVE('',#16,#15,#98,.T.);
#21=ORIENTED_EDGE('',*,*,#19,.T.);\n#22=ORIENTED_EDGE('',*,*,#20,.T.);\n#23=EDGE_LOOP('',(#21,#22));\n#24=FACE_BOUND('',#23,.T.);\n#25=VERTEX_LOOP('',#17);\n#26=FACE_BOUND('',#25,.T.);
ROUND
#29=ORIENTED_EDGE('',*,*,#20,.F.);\n#30=ORIENTED_EDGE('',*,*,#19,.F.);\n#31=EDGE_LOOP('',(#29,#30));\n#32=FACE_BOUND('',#31,.T.);\n#33=PLANE('',#11);\n#34=ADVANCED_FACE('',(#32),#33,.T.);
#35=CLOSED_SHELL('',(#28,#34));\n#36=MANIFOLD_SOLID_BREP('',#35);\n#37=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#36),#5);
#38=APPLICATION_CONTEXT('');\n#39=PRODUCT_CONTEXT('',#38,'mechanical');\n#40=PRODUCT('a','a','',(#39));\n#41=PRODUCT_DEFINITION_FORMATION('','',#40);\n#42=PRODUCT_DEFINITION_CONTEXT('part definition',#38,'design');\n#43=PRODUCT_DEFINITION('','',#41,#42);\n#44=PRODUCT_DEFINITION_SHAPE('','',#43);\n#45=SHAPE_DEFINITION_REPRESENTATION(#44,#37);\nENDSEC;\nEND-ISO-10303-21;\n";
        let step = step.replace("RIMS", rims).replace("ROUND", round).replace("TIPS", if tip.is_some() { "(#24,#26)" } else { "(#24)" }).replace("TIP", &format!("{:?}", tip.unwrap_or(1.0)));
        cadmpeg_codec_step::StepCodec::default().decode(&mut std::io::Cursor::new(step.as_bytes()), &DecodeOptions::default()).unwrap().ir().geometry.clone()
    }
    pub const RIMS: &str = "#18=CIRCLE('',#10,3.);\n#98=CIRCLE('',#10,3.);";
    /// A cone whose tip is only a corner in the face.
    #[test]
    fn a_tip_gets_its_line() { assert!((sound(&cap("#27=CONICAL_SURFACE('',#11,3.,0.7853981633974483);\n#28=ADVANCED_FACE('',TIPS,#27,.T.);", RIMS, Some(3.0))) - 9.0 * PI).abs() < 1e-6); }
    /// A pulled ellipse, whose face has no seam in the file, and which is only a rule there.
    #[test]
    fn a_pulled_curve_stays_exact() { assert!((sound(&file("sldprt/sketch_ellipse.SLDPRT")) - PI * 5.0 * 2.5 * 5.0).abs() < 1e-6); }
    /// The seam of the coil is on another side of its tube than that of its surface. The part is right only if the coil is.
    #[test]
    fn a_coil_is_sound() { sound(&file("f3d/coil_face_cut.f3d")); }
}

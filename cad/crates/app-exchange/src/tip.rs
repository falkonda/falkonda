//! Round faces that close to a point. The tube of a ring that is wider than the ring itself crosses the axis, and a dome or a
//! nose is often the part of it around that point. The file has only the border of such a face, however it is cut. The kernel
//! needs to know that the point belongs to the face, else it takes the border for all there is and draws the face flat across.
//! So the face gets a line from a corner of its border up to the point, there and back, as a cap of a ball does in `mend`.
use crate::sketch::{point3, vec3};
use crate::spline::{Rows, NEAR};
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::geometry::analytic::{CircleCurve, TorusSurface};
use cadmpeg_ir::geometry::nurbs::{NurbsCurve, NurbsSurface, NurbsSurfaceAxis};
use cadmpeg_ir::geometry::procedural_surfaces::ProceduralSurfaceDefinition as Rule;
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry, SolvedSurfaceGeometry, SurfaceGeometry};
use cadmpeg_ir::ids::{CoedgeId, CurveId, EdgeId, LoopId, PointId, SurfaceId, VertexId};
use cadmpeg_ir::math::{Point3, Vector3};
use cadmpeg_ir::scalar::{FinitePoint3, ParameterInterval};
use cadmpeg_ir::topology::{Coedge, Edge, EdgeCarrier, EdgeEnds, LoopBoundary, Point, Sense, Vertex};
use kern_math::Vec3;
use std::f64::consts::{PI, TAU};

fn pos(v: Vec3) -> Point3 { Point3 { x: v.x, y: v.y, z: v.z } }
fn dir(v: Vec3) -> Vector3 { Vector3 { x: v.x, y: v.y, z: v.z } }

/// The line to the tip: where it goes into the border, its arc, and the surface that begins there.
struct Line { face: usize, border: LoopId, at: usize, from: VertexId, tip: Vec3, center: Vec3, axis: Vec3, start: Vec3, r: f64, angle: f64, surface: TorusSurface }

pub fn tips(t: &mut Topology) {
    let found: Vec<Line> = (0..t.faces.len()).filter_map(|i| find(t, i)).collect();
    for (n, l) in found.into_iter().enumerate() { put(t, n, l); }
    let found: Vec<Dome> = (0..t.faces.len()).filter_map(|i| dome(t, i)).collect();
    for (n, d) in found.into_iter().enumerate() { let _ = open(t, n, d); }
}

/// A curve turned around an axis that it meets: the face around that tip, and its line from the border to the tip.
struct Dome { face: usize, ends: [Vec3; 2], line: NurbsCurve, surface: NurbsSurface }

/// The turned curve is no part of a circle, else `mend` has made a ball or a ring of it.
fn dome(t: &Topology, face: usize) -> Option<Dome> {
    let f = &t.faces[face];
    let SurfaceGeometry::Procedural { construction, cache: None } = &t.surfaces.iter().find(|s| s.id == f.surface)?.geometry else { return None };
    let Rule::AxisRevolution(q) = t.procedural_surfaces.iter().find(|p| p.id == *construction)?.definition() else { return None };
    let own: Vec<_> = t.loops.iter().filter(|l| l.face == f.id).collect();
    let [a, b] = own[..] else { return None };
    let (rim, tip) = match (&a.boundary, &b.boundary) { (LoopBoundary::Ring(_), LoopBoundary::Vertex { vertex, .. }) => (a, vertex), (LoopBoundary::Vertex { vertex, .. }, LoopBoundary::Ring(_)) => (b, vertex), _ => return None };
    let (o, z) = (point3(q.axis_origin()), vec3(q.axis_direction().as_raw()));
    let flat = |p: Vec3| p - o - z * (p - o).dot(z);
    let (from, to) = (crate::slit::place(t, &crate::slit::enters(t, rim.coedges().first()?)?)?, crate::slit::place(t, tip)?);
    let side = flat(from).normalized()?;
    if flat(to).norm() > NEAR { return None; }
    // The curve is turned to where the border begins.
    let curve = t.curves.iter().find(|c| c.id == *q.directrix())?;
    let turn = |p: Vec3, by: f64| { let r = flat(p); p - r + r * by.cos() + z.cross(r) * by.sin() };
    let to_side = |p: Vec3| { let r = flat(p); r.cross(side).dot(z).atan2(r.dot(side)) };
    let (row, back) = match curve.geometry.solved()? {
        SolvedCurveGeometry::Ellipse(e) => {
            let (c, x) = (point3(e.center()), vec3(e.frame().reference().as_raw()));
            let y = vec3(e.frame().axis().as_raw()).cross(x);
            let (l, w) = (e.major_radius().get(), e.minor_radius().get());
            // The ellipse lies on both sides of the axis. Which one is turned tells where the face looks to.
            let far = match curve.parameter_range { Some(r) => { let [a, b] = r.endpoints(); let m = 0.5 * (a + b); c + x * (l * m.cos()) + y * (w * m.sin()) } None => [x * l, y * w, -x * l, -y * w].into_iter().map(|d| c + d).max_by(|a, b| flat(*a).norm().total_cmp(&flat(*b).norm()))? };
            [to_side(far), to_side(far) + PI].into_iter().find_map(|by| {
                let way = |d: Vec3| turn(o + d, by) - turn(o, by);
                let (c, x, y) = (turn(c, by), way(x), way(y));
                let angle = |p: Vec3| ((p - c).dot(y) / w).atan2((p - c).dot(x) / l);
                let (a, b) = (angle(from), angle(to));
                let short = (b - a + PI).rem_euclid(TAU) - PI;
                [short, short - TAU * short.signum()].into_iter().find_map(|s| {
                    let r = Rows::arc(c, x * l, y * w, a, a + s)?;
                    fits(&r, from, to, &|p| flat(p).dot(side)).then_some((r, s < 0.0))
                })
            })?
        }
        SolvedCurveGeometry::Nurbs(c) => {
            let r = Rows::curve(c)?;
            let far = r.points(0).into_iter().max_by(|a, b| flat(*a).norm().total_cmp(&flat(*b).norm()))?;
            [to_side(far), to_side(far) + PI].into_iter().find_map(|by| {
                let r = r.moved(&|p| turn(p, by));
                let (a, b) = (r.find(from, 0, None, NEAR)?, r.find(to, 0, None, NEAR)?);
                if (a - b).abs() < 1e-9 { return None; }
                let part = r.cut(a.min(b), a.max(b));
                let part = if a > b { part.back() } else { part };
                fits(&part, from, to, &|p| flat(p).dot(side)).then_some((part, a > b))
            })?
        }
        _ => return None,
    };
    let s = row.around(o, z)?;
    let surface = NurbsSurface::new(NurbsSurfaceAxis::new(s.u_degree(), s.u_knots().to_vec(), false), NurbsSurfaceAxis::new(s.v_degree(), s.v_knots().to_vec(), false), s.pole_grid().clone(), back).ok()?;
    Some(Dome { face, ends: [from, to], line: row.lane()?, surface })
}
/// Whether a line goes from one place to another and stays on its side of the axis.
fn fits(r: &Rows, from: Vec3, to: Vec3, out: &dyn Fn(Vec3) -> f64) -> bool {
    let l = r.points(0);
    l[0].dist(from) < NEAR && l[l.len() - 1].dist(to) < NEAR && l[1..l.len() - 1].iter().all(|p| out(*p) > 0.0)
}
fn open(t: &mut Topology, n: usize, d: Dome) -> Option<()> {
    let range = { let k = d.line.knots(); [*k.first()?, *k.last()?] };
    crate::slit::slit(t, d.face, &format!("exchange:dome#{n}"), d.ends, SolvedCurveGeometry::Nurbs(d.line), range)?;
    let mut own = t.surfaces.iter().find(|s| s.id == t.faces[d.face].surface)?.clone();
    own.id = SurfaceId::mint(format!("exchange:dome:surface#{n}")).ok()?;
    own.geometry = SurfaceGeometry::Solved(SolvedSurfaceGeometry::Nurbs(d.surface));
    t.faces[d.face].surface = own.id.clone();
    t.surfaces.push(own);
    Some(())
}

fn find(t: &Topology, face: usize) -> Option<Line> {
    let f = &t.faces[face];
    let s = t.surfaces.iter().find(|s| s.id == f.surface)?.geometry.solved()?;
    let SolvedSurfaceGeometry::Torus(g) = s else { return None };
    let (o, z, wide, r) = (point3(g.center()), vec3(g.frame().axis().as_raw()), g.major_radius().get(), g.minor_radius().get().abs());
    if wide.abs() >= r - 1e-9 || wide <= 0.0 { return None; }
    // Every border as points, one run for each edge.
    let borders: Vec<(LoopId, Vec<Vec<Vec3>>)> = t.loops.iter().filter(|l| l.face == f.id).map(|l| {
        let way = l.coedges().iter().map(|c| {
            let c = t.coedges.iter().find(|x| x.id == *c)?;
            let mut w = crate::mend::run(t, t.edges.iter().find(|e| e.id == c.edge)?)?;
            if c.sense == Sense::Reversed { w.reverse(); }
            Some(w)
        }).collect::<Option<Vec<_>>>()?;
        Some((l.id.clone(), way))
    }).collect::<Option<_>>()?;
    let turn = |w: &[Vec<Vec3>]| crate::mend::turns(&w.concat(), o, z);
    let mut round = borders.iter().filter(|b| !b.1.is_empty() && turn(&b.1).abs() > PI);
    let (rim, None) = (round.next()?, round.next()) else { return None };
    // The face lies to the left of its border, looked at from outside of the solid.
    let p = rim.1[0][rim.1[0].len() / 2];
    let flat = |p: Vec3| p - o - z * (p - o).dot(z);
    let out = flat(p).normalized()?;
    let lens = (((p - o) + out * wide).norm() - r).abs() < (((p - o) - out * wide).norm() - r).abs();
    let over = |d: Vec3| if lens { -d } else { d };
    // On the far side of the axis a ring looks inwards, unless its own numbers run the other way, as those of a lens in SolidWorks do.
    let leans = vec3(s.normal_at(pos(p))?.as_raw()).dot(out) * if (f.sense == Sense::Forward) == (lens == g.parameter_frame_reversed()) { 1.0 } else { -1.0 };
    if leans.abs() < 1e-3 { return None; }
    let up = (turn(&rim.1) > 0.0) == (leans > 0.0);
    let tip = o + z * ((r * r - wide * wide).sqrt() * if up { 1.0 } else { -1.0 });
    // The way up from a corner must not cross any border.
    let height = |p: Vec3, d: Vec3| { let q = p - o - over(d) * wide; q.dot(z).atan2(q.dot(d)) * if up { 1.0 } else { -1.0 } };
    let free = |d: Vec3, from: f64, own: Vec3| {
        let far = |p: Vec3| flat(p).dot(z.cross(d)).atan2(flat(p).dot(d));
        !borders.iter().flat_map(|b| &b.1).any(|w| w.windows(2).any(|w| {
            let (a, b) = (far(w[0]), far(w[1]));
            if a * b > 0.0 || (a - b).abs() > PI || w[0].dist(own) < 1e-6 || w[1].dist(own) < 1e-6 { return false; }
            let k = if a == b { 0.5 } else { a / (a - b) };
            let q = w[0] + (w[1] - w[0]) * k;
            height(q, flat(q).normalized().unwrap_or(d)) > from
        }))
    };
    let l = t.loops.iter().find(|l| l.id == rim.0)?;
    let corners = rim.1.iter().enumerate().filter_map(|(k, w)| {
        let from = crate::slit::enters(t, l.coedges().get(k)?)?;
        let p = crate::slit::place(t, &from)?;
        if p.dist(w[0]) > 1e-3 { return None; }
        let side = flat(p).normalized()?;
        let h = height(p, side);
        free(side, h, p).then_some((k, from, p, side, h))
    });
    // (the highest, so that the line is short)
    let (at, from, p, side, _) = corners.max_by(|a, b| a.4.total_cmp(&b.4))?;
    let center = o + over(side) * wide;
    let (a, b) = ((p - center).normalized()?, (tip - center).normalized()?);
    let angle = a.cross(b).norm().atan2(a.dot(b));
    if !(1e-6..3.0).contains(&angle) || ((p - center).norm() - r).abs() > 1e-4 { return None; }
    let s = TorusSurface::try_new(pos(o), dir(z), dir(over(side)), wide, r).ok()?;
    let surface = TorusSurface::with_parameter_frame_reversed(s.center(), *s.frame(), s.major_radius(), s.minor_radius(), g.parameter_frame_reversed());
    Some(Line { face, border: rim.0.clone(), at, from, tip, center, axis: a.cross(b).normalized()?, start: a, r, angle: angle.min(TAU), surface })
}

fn put(t: &mut Topology, n: usize, l: Line) -> Option<()> {
    let name = |k: &str| format!("exchange:tip:{k}#{n}");
    let (point, vertex, curve, edge) = (PointId::mint(name("point")).ok()?, VertexId::mint(name("vertex")).ok()?, CurveId::mint(name("curve")).ok()?, EdgeId::mint(name("edge")).ok()?);
    let (up, down) = (CoedgeId::mint(name("up")).ok()?, CoedgeId::mint(name("down")).ok()?);
    let circle = CircleCurve::try_new(pos(l.center), dir(l.axis), dir(l.start), l.r).ok()?;
    let mut own = t.surfaces.iter().find(|s| s.id == t.faces[l.face].surface)?.clone();
    own.id = SurfaceId::mint(name("surface")).ok()?;
    own.geometry = SurfaceGeometry::Solved(SolvedSurfaceGeometry::Torus(l.surface));
    let (range, place) = (ParameterInterval::new([0.0, l.angle]).ok()?, FinitePoint3::new(pos(l.tip))?);
    let border = t.loops.iter_mut().find(|b| b.id == l.border)?;
    let mut ring = border.coedges().to_vec();
    ring.splice(l.at..l.at, [up.clone(), down.clone()]);
    border.replace_ring(ring, vec![]).ok()?;
    // The curves on the face counted from the old beginning.
    let borders: Vec<LoopId> = t.loops.iter().filter(|b| b.face == t.faces[l.face].id).map(|b| b.id.clone()).collect();
    for c in t.coedges.iter_mut().filter(|c| borders.contains(&c.owner_loop)) { c.pcurves.clear(); c.use_curve = None; }
    t.faces[l.face].surface = own.id.clone();
    t.surfaces.push(own);
    t.points.push(Point::new(point.clone(), place, None));
    t.vertices.push(Vertex { id: vertex.clone(), point, tolerance: None });
    t.curves.push(Curve { id: curve.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Circle(circle)), parameter_range: None, source_object: None });
    t.edges.push(Edge { id: edge.clone(), carrier: EdgeCarrier::Bounded(curve, range), ends: Some(EdgeEnds::new(l.from, vertex)), tolerance: None });
    for (id, other, sense) in [(up.clone(), down.clone(), Sense::Forward), (down, up, Sense::Reversed)] { t.coedges.push(Coedge { id, owner_loop: l.border.clone(), edge: edge.clone(), radial_next: other, sense, pcurves: vec![], use_curve: None }); }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::SolvedCurveGeometry;
    use cadmpeg_ir::scalar::IncreasingParameterInterval;
    use crate::slit::tests::{cap, sound, RIMS};
    use std::f64::consts::PI;

    const ROUND: &str = "#100=ELLIPSE('',#101,3.,2.);\n#101=AXIS2_PLACEMENT_3D('',#6,#102,#8);\n#102=DIRECTION('',(0.,-1.,0.));\n#105=AXIS1_PLACEMENT('',#6,#7);\n#27=SURFACE_OF_REVOLUTION('',#100,#105);\n#28=ADVANCED_FACE('',TIPS,#27,SIDE);";
    #[track_caller]
    fn is(t: cadmpeg_ir::brep::Topology, want: f64) { let v = sound(&t); assert!((v - want).abs() < 1e-5 * want, "{v}, not {want}"); }

    /// Half an ellipsoid, as a quarter of an ellipse that is turned.
    #[test]
    fn a_turned_curve_ends_in_a_point() {
        let half = |from: f64, side: &str| {
            let mut t = cap(&ROUND.replace("SIDE", side), RIMS, Some(2.0));
            for c in &mut t.curves { if matches!(c.geometry.solved(), Some(SolvedCurveGeometry::Ellipse(_))) { c.parameter_range = IncreasingParameterInterval::new([from, from + PI / 2.0]); } }
            t
        };
        is(half(0.0, ".T."), 12.0 * PI);
        // Turned from the other side of the axis, where the border does not begin. There the curve goes down.
        is(half(PI / 2.0, ".F."), 12.0 * PI);
    }
    /// The tube of a ring that is wider than the ring closes in two points: outside like an apple, inside like a lens.
    #[test]
    fn a_wide_ring_ends_in_a_point() {
        let round = |r: f64, out: &str, side: &str| format!("#27=DEGENERATE_TOROIDAL_SURFACE('',#10,1.,{r:?},{out});\n#28=ADVANCED_FACE('',TIPS,#27,{side});");
        // Around its point the apple has a hollow.
        let (h, whole) = (3f64.sqrt(), 10.0 - 8.0 / 3.0 + 2.0 * PI);
        let hollow = (10.0 - 8.0 / 3.0 - 2.0 * PI) - (5.0 * h - h * h * h / 3.0 - h - 4.0 * (h / 2.0).asin());
        is(cap(&round(2.0, ".T.", ".T."), RIMS, None), PI * (whole - hollow));
        let h = 15f64.sqrt();
        is(cap(&round(4.0, ".F.", ".F."), RIMS, None), PI * (17.0 * h - h * h * h / 3.0 - h - 16.0 * (h / 4.0).asin()));
    }
}

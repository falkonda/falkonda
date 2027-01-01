//! Surfaces without a border. Old files, and those of programs for free forms, only list surfaces and leave out that each of them is
//! a face from end to end. Here each gets its own four sides as its border.
use crate::spline::Rows;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry, SolvedSurfaceGeometry};
use cadmpeg_ir::ids::{BodyId, CoedgeId, CurveId, EdgeId, FaceId, LoopId, PointId, RegionId, ShellId, SurfaceId, VertexId};
use cadmpeg_ir::math::Point3;
use cadmpeg_ir::scalar::FinitePoint3;
use cadmpeg_ir::topology::{Body, BodyKind, Coedge, Edge, EdgeCarrier, EdgeEnds, Face, FaceLoops, Loop, LoopBoundary, LoopRing, Point, Region, Sense, Shell, Vertex};
use kern_math::Vec3;

/// Makes faces of the surfaces if the file has no face at all. Gives back how many.
pub fn faces(ir: &mut CadIr) -> usize {
    if !ir.geometry.faces.is_empty() { return 0; }
    let told = format!("{:?}{:?}", ir.geometry.procedural_surfaces, ir.geometry.procedural_curves);
    let l: Vec<SurfaceId> = ir.geometry.surfaces.iter().filter(|s| matches!(s.geometry.solved(), Some(SolvedSurfaceGeometry::Nurbs(_)))).map(|s| s.id.clone())
        // not those that others are made of
        .filter(|s| !told.contains(&format!("\"{}\"", s.as_str()))).collect();
    let mut n = 0;
    // some programs write a surface twice, and two that lie on each other would close to a solid without an inside
    let places = |s: &SurfaceId| match ir.geometry.surfaces.iter().find(|x| x.id == *s).and_then(|x| x.geometry.solved()) {
        Some(SolvedSurfaceGeometry::Nurbs(g)) => { let r = Rows::surface(g, false); (0..r.width()).flat_map(|i| r.points(i)).collect::<Vec<_>>() }
        _ => vec![],
    };
    let mut had: Vec<Vec<Vec3>> = vec![];
    let l: Vec<SurfaceId> = l.into_iter().filter(|s| { let p = places(s); let twice = had.iter().any(|h| h.len() == p.len() && h.iter().zip(&p).all(|(a, b)| a.dist(*b) < 1e-6)); if !twice { had.push(p); } !twice }).collect();
    for s in l { if one(&mut ir.geometry, &s, n).is_some() { n += 1; } }
    n
}
fn one(t: &mut Topology, s: &SurfaceId, n: usize) -> Option<()> {
    let Some(SolvedSurfaceGeometry::Nurbs(g)) = t.surfaces.iter().find(|x| x.id == *s)?.geometry.solved() else { return None };
    let (u, v) = (Rows::surface(g, false), Rows::surface(g, true));
    let ([a, b], [c, d]) = (u.ends(), v.ends());
    // around it, with its inside on the left: along v = c, up u = b, back along v = d, down u = a
    let sides = [(v.line(&u, c)?, false), (u.line(&v, b)?, false), (v.line(&u, d)?, true), (u.line(&v, a)?, true)];
    let name = |k: &str, i: usize| format!("exchange:whole:{k}#{n}:{i}");
    let (body, region, shell, face, ring) = (BodyId::mint(name("body", 0)).ok()?, RegionId::mint(name("region", 0)).ok()?, ShellId::mint(name("shell", 0)).ok()?, FaceId::mint(name("face", 0)).ok()?, LoopId::mint(name("loop", 0)).ok()?);
    let mut vertices = vec![];
    for (i, (line, back)) in sides.iter().enumerate() {
        let r = Rows::curve(line)?;
        let p: Vec3 = r.at(r.ends()[usize::from(*back)], 0);
        let (point, vertex) = (PointId::mint(name("point", i)).ok()?, VertexId::mint(name("vertex", i)).ok()?);
        t.points.push(Point::new(point.clone(), FinitePoint3::new(Point3 { x: p.x, y: p.y, z: p.z })?, None));
        t.vertices.push(Vertex { id: vertex.clone(), point, tolerance: None });
        vertices.push(vertex);
    }
    let mut uses = vec![];
    for (i, (line, back)) in sides.into_iter().enumerate() {
        let (curve, edge, coedge) = (CurveId::mint(name("curve", i)).ok()?, EdgeId::mint(name("edge", i)).ok()?, CoedgeId::mint(name("use", i)).ok()?);
        let (from, to) = (vertices[i].clone(), vertices[(i + 1) % 4].clone());
        t.curves.push(Curve { id: curve.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Nurbs(line)), parameter_range: None, source_object: None });
        t.edges.push(Edge { id: edge.clone(), carrier: EdgeCarrier::Curve(curve), ends: Some(if back { EdgeEnds::new(to, from) } else { EdgeEnds::new(from, to) }), tolerance: None });
        t.coedges.push(Coedge { id: coedge.clone(), owner_loop: ring.clone(), edge, radial_next: coedge.clone(), sense: if back { Sense::Reversed } else { Sense::Forward }, pcurves: vec![], use_curve: None });
        uses.push(coedge);
    }
    t.loops.push(Loop { id: ring.clone(), face: face.clone(), boundary: LoopBoundary::Ring(LoopRing::new(uses, vec![]).ok()?) });
    t.faces.push(Face { id: face, shell: shell.clone(), surface: s.clone(), sense: Sense::Forward, loops: FaceLoops::unspecified(vec![ring]), name: None, color: None, tolerance: None });
    t.shells.push(Shell::new(shell.clone(), region.clone()));
    t.regions.push(Region::new(region, body.clone(), vec![shell]));
    t.bodies.push(Body { id: body, kind: BodyKind::Sheet, transform: None, name: None, color: None, visible: None, unstated: None });
    Some(())
}

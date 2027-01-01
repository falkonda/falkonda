//! Which spline surfaces are really a plane, a cylinder, a cone, a ball or a ring. Files of surfaces write nearly everything as
//! splines, and as such a face takes longer, its area is less exact, and nobody can pick it for a hole or a sketch.
//! A surface only becomes another one if it is the same to the last digit that files have.
use crate::spline::Rows;
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::geometry::analytic::{SphereSurface, TorusSurface};
use cadmpeg_ir::geometry::nurbs::NurbsSurface;
use cadmpeg_ir::geometry::{ProceduralSurface, procedural_surfaces::ProceduralSurfaceDefinition as Rule};
use cadmpeg_ir::geometry::surface_payloads::AxisRevolutionSurfaceConstruction;
use cadmpeg_ir::geometry::{SolvedSurfaceGeometry as Solved, Surface, SurfaceGeometry};
use cadmpeg_ir::ids::SurfaceId;
use cadmpeg_ir::math::{Point3, Vector3};
use cadmpeg_ir::topology::Sense;
use kern_math::Vec3;
use std::collections::HashMap;

/// A surface may be this far from the plain one.
const LOOSE: f64 = 2e-5;
/// Points in each direction. The first and the last are the borders.
const N: usize = 13;

fn pos(v: Vec3) -> Point3 { Point3 { x: v.x, y: v.y, z: v.z } }
fn dir(v: Vec3) -> Vector3 { Vector3 { x: v.x, y: v.y, z: v.z } }
fn square(a: Vec3) -> Option<Vec3> { a.cross(if a.x.abs() < 0.6 { Vec3::X } else { Vec3::Y }).normalized() }

/// A curve turned part of the way around an axis is written as one turned all around: the border of its face says how far it goes.
pub fn turned(t: &mut Topology) {
    let mut over = std::collections::HashSet::new();
    for p in &mut t.procedural_surfaces {
        let Rule::Revolution(q) = p.definition() else { continue };
        let of: Vec<&Surface> = t.surfaces.iter().filter(|s| matches!(&s.geometry, SurfaceGeometry::Procedural { construction, cache: None } if *construction == p.id)).collect();
        if of.is_empty() { continue; }
        // the full one goes around first, and then along its curve
        if !*q.transposed() { over.extend(of.iter().map(|s| s.id.clone())); }
        let new = AxisRevolutionSurfaceConstruction::from_parts(q.directrix().clone(), q.axis_origin(), q.axis_direction());
        *p = ProceduralSurface::new(p.id.clone(), Rule::AxisRevolution(new), None);
    }
    for f in t.faces.iter_mut().filter(|f| over.contains(&f.surface)) { f.sense = if f.sense == Sense::Forward { Sense::Reversed } else { Sense::Forward }; }
}
/// Every face gets the plain surface that its spline is.
pub fn plain(t: &mut Topology) {
    turned(t);
    let used: std::collections::HashSet<&str> = t.faces.iter().map(|f| f.surface.as_str()).collect();
    let mut made: HashMap<String, (SurfaceId, bool)> = HashMap::new();
    let mut new = vec![];
    for s in t.surfaces.iter().filter(|s| used.contains(s.id.as_str())) {
        let Some(Solved::Nurbs(n)) = s.geometry.solved() else { continue };
        let (Some((g, same)), Ok(id)) = (of(n), SurfaceId::mint(format!("exchange:known:surface#{}", new.len()))) else { continue };
        made.insert(s.id.as_str().to_string(), (id.clone(), same));
        new.push(Surface { id, geometry: SurfaceGeometry::Solved(g), ..s.clone() });
    }
    let mut loops = std::collections::HashSet::new();
    for f in &mut t.faces {
        let Some((id, same)) = made.get(f.surface.as_str()) else { continue };
        loops.extend(f.loops.stated().cloned());
        f.surface = id.clone();
        if !same { f.sense = if f.sense == Sense::Forward { Sense::Reversed } else { Sense::Forward }; }
    }
    for c in t.coedges.iter_mut().filter(|c| loops.contains(&c.owner_loop)) { c.pcurves.clear(); c.use_curve = None; }
    t.surfaces.extend(new);
}

/// The plain surface, and whether it looks to the same side as the spline.
fn of(s: &NurbsSurface) -> Option<(Solved, bool)> {
    let (u, v) = (Rows::surface(s, false), Rows::surface(s, true));
    let grid = points(&u, &v)?;
    let turned: Vec<Vec<Vec3>> = (0..N).map(|j| grid.iter().map(|r| r[j]).collect()).collect();
    let all: Vec<Vec3> = grid.iter().flatten().copied().collect();
    // where it looks to, in the middle of the largest of its fields, as one side may end in a point
    let (m, normal) = (0..N - 1).flat_map(|i| (0..N - 1).map(move |j| (i, j))).map(|(i, j)| {
        let [a, b, c, d] = [grid[i][j], grid[i + 1][j], grid[i][j + 1], grid[i + 1][j + 1]];
        ((a + b + c + d) * 0.25, (d - a).cross(c - b))
    }).max_by(|a, b| a.1.norm().total_cmp(&b.1.norm()))?;
    let normal = normal.normalized()?;
    let good = |f: &dyn Fn(Vec3) -> f64| all.iter().all(|p| f(*p).abs() < LOOSE);
    if good(&|p| (p - m).dot(normal)) || flat(&all).is_some_and(|(o, n)| good(&|p| (p - o).dot(n))) {
        let (o, n) = flat(&all).unwrap_or((m, normal));
        let n = if n.dot(normal) < 0.0 { n * -1.0 } else { n };
        let side = square(n)?;
        return Some((Solved::Plane(cadmpeg_ir::geometry::analytic::PlaneSurface::try_new(pos(o), dir(n), dir(side)).ok()?), true));
    }
    if let Some((c, r)) = ball(&all) && good(&|p| p.dist(c) - r) {
        // Closed around, its axis is where it comes together. A piece of a ball has its ends of the axis beside it.
        let around = [&grid, &turned].into_iter().find(|g| (0..N).all(|j| g[0][j].dist(g[N - 1][j]) < LOOSE) && (0..N).any(|j| g[0][j].dist(g[N / 2][j]) > LOOSE));
        let (z, x) = match around {
            Some(g) => { let k = N / 2; let z = (g[N / 3][k] - g[0][k]).cross(g[2 * N / 3][k] - g[0][k]).normalized()?; let d = g[0][k] - c; (z, (d - z * d.dot(z)).normalized()?) }
            None => { let d = all.iter().fold(Vec3::ZERO, |s, p| s + (*p - c)).normalized()?; (square(d)?, d * -1.0) }
        };
        return Some((Solved::Sphere(SphereSurface::try_new(pos(c), dir(z), dir(x), r).ok()?), (m - c).dot(normal) > 0.0));
    }
    // a straight line that is turned around an axis
    for (g, closed) in [&grid, &turned].into_iter().map(|g| (g, (0..N).all(|j| g[0][j].dist(g[N - 1][j]) < LOOSE))) {
        if g.iter().any(|l| { let d = (l[N - 1] - l[0]).normalized().unwrap_or(Vec3::Z); l.iter().any(|p| (*p - l[0]).cross(d).norm() > LOOSE) }) { continue; }
        // the wider rim says where the axis is; the other one may be only a tip
        let rim = |k: usize| arc(&g.iter().map(|l| l[k]).collect::<Vec<_>>());
        let Some((o, z, _)) = [rim(0), rim(N - 1)].into_iter().flatten().max_by(|a, b| a.2.total_cmp(&b.2)) else { continue };
        let i = if closed { 0 } else { N / 2 };
        let (p, q) = (g[i][0], g[i][N - 1]);
        let over = |p: Vec3| { let d = p - o; if closed { p } else { p - (d - z * d.dot(z)) * 2.0 } };
        let Some((made, _)) = crate::mend::spun_line(over(p), over(q), o, z) else { continue };
        let line = |p: Vec3| { let d = p - o; (d.dot(z), (d - z * d.dot(z)).norm()) };
        let ((a, r), (b, w)) = (line(p), line(q));
        let long = (b - a).hypot(w - r);
        if long < 1e-6 || !good(&|x| { let (h, d) = line(x); ((h - a) * (w - r) - (d - r) * (b - a)) / long }) { continue; }
        let d = m - o;
        let out = (d - z * d.dot(z)).normalized()?;
        return Some((made, normal.dot(out) > 0.0));
    }
    // an arc that is turned around an axis beside it
    for g in [&grid, &turned] {
        let Some(l) = g.iter().map(|l| arc(l)).collect::<Option<Vec<_>>>() else { continue };
        let r = l[0].2;
        if l.iter().any(|a| (a.2 - r).abs() > LOOSE) { continue; }
        let Some((o, z, wide)) = arc(&l.iter().map(|a| a.0).collect::<Vec<_>>()) else { continue };
        if wide < r + 1e-4 { continue; }
        let to = |p: Vec3| { let d = p - o; let h = d.dot(z); let f = d - z * h; (h, f, f.norm()) };
        if !good(&|p| { let (h, _, d) = to(p); h.hypot(d - wide) - r }) { continue; }
        let closed = l[0].0.dist(l[N - 1].0) < LOOSE;
        let x = if closed { l[0].0 - o } else { o - l[N / 2].0 }.normalized()?;
        let (_, f, _) = to(m);
        let core = o + f.normalized()? * wide;
        return Some((Solved::Torus(TorusSurface::try_new(pos(o), dir(z), dir(x), wide, r).ok()?), (m - core).dot(normal) > 0.0));
    }
    None
}
/// Points all over it.
fn points(u: &Rows, v: &Rows) -> Option<Vec<Vec<Vec3>>> {
    let ([a, b], [c, d]) = (u.ends(), v.ends());
    let at = |a: f64, b: f64, i: usize| if i == N - 1 { b } else { a + (b - a) * i as f64 / (N - 1) as f64 };
    (0..N).map(|i| {
        let line = Rows::curve(&u.line(v, at(a, b, i))?)?;
        Some((0..N).map(|j| line.at(at(c, d, j), 0)).collect())
    }).collect()
}
/// The plane through points that are far apart.
fn flat(l: &[Vec3]) -> Option<(Vec3, Vec3)> {
    let a = l[0];
    let b = *l.iter().max_by(|p, q| p.dist(a).total_cmp(&q.dist(a)))?;
    let c = *l.iter().max_by(|p, q| (**p - a).cross(b - a).norm().total_cmp(&(**q - a).cross(b - a).norm()))?;
    Some((a, (b - a).cross(c - a).normalized()?))
}
/// The ball through points that are far apart.
fn ball(l: &[Vec3]) -> Option<(Vec3, f64)> {
    let (a, n) = flat(l)?;
    let b = *l.iter().max_by(|p, q| p.dist(a).total_cmp(&q.dist(a)))?;
    let c = *l.iter().max_by(|p, q| (**p - a).cross(b - a).norm().total_cmp(&(**q - a).cross(b - a).norm()))?;
    let d = *l.iter().max_by(|p, q| (**p - a).dot(n).abs().total_cmp(&(**q - a).dot(n).abs()))?;
    let (x, y, z) = (b - a, c - a, d - a);
    let det = x.dot(y.cross(z));
    if det.abs() < 1e-9 * x.norm() * y.norm() * z.norm() { return None; }
    let o = (y.cross(z) * x.dot(x) + z.cross(x) * y.dot(y) + x.cross(y) * z.dot(z)) / (2.0 * det);
    (o.norm() < 1e5).then_some((a + o, o.norm()))
}
/// Middle, axis and radius of the arc through points in a row. Around the axis it goes the way of the points.
fn arc(l: &[Vec3]) -> Option<(Vec3, Vec3, f64)> {
    let n = l.len() - 1;
    let (p, u, v) = (l[0], l[n / 3] - l[0], l[2 * n / 3] - l[0]);
    let w = u.cross(v);
    let z = w.normalized()?;
    let o = p + (w.cross(u) * v.dot(v) + v.cross(w) * u.dot(u)) / (2.0 * w.dot(w));
    let r = p.dist(o);
    ((1e-4..1e5).contains(&r) && l.iter().all(|x| (x.dist(o) - r).abs() < LOOSE && (*x - o).dot(z).abs() < LOOSE)).then_some((o, z, r))
}

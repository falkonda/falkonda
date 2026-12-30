//! A tube along a curve is a spline surface that meets itself. Fusion and SolidWorks often put the seam of the face on another
//! side of the tube than the surface has it, and then the kernel cannot tell the two sides of the seam apart: the face comes
//! out damaged, with a wrong volume. Here the surface is turned until it begins at the seam of the face. The shape stays.
use crate::sketch::{point3, vec3};
use crate::spline::{self, Rows};
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::geometry::nurbs::NurbsSurface;
use cadmpeg_ir::eval::helix_nurbs::helix_surface_nurbs;
use cadmpeg_ir::geometry::procedural_surfaces::ProceduralSurfaceDefinition;
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry, SolvedSurfaceGeometry, SurfaceGeometry};
use cadmpeg_ir::ids::{CoedgeId, CurveId, EdgeId, LoopId, PointId, SurfaceId, VertexId};
use cadmpeg_ir::scalar::{ParameterInterval, PositiveLength};
use cadmpeg_ir::topology::EdgeCarrier;
use kern_math::Vec3;
use std::collections::{HashMap, HashSet};

const NEAR: f64 = 1e-5;

pub fn seams(t: &mut Topology) {
    let mut around: HashMap<&LoopId, Vec<(&CoedgeId, &EdgeId)>> = HashMap::new();
    for c in &t.coedges { around.entry(&c.owner_loop).or_default().push((&c.id, &c.edge)); }
    let ends: HashMap<&EdgeId, (&VertexId, bool)> = t.edges.iter().filter_map(|e| { let n = e.ends.as_ref()?; Some((&e.id, (&n.start, n.start == n.end))) }).collect();
    let points: HashMap<&PointId, Vec3> = t.points.iter().map(|p| (&p.id, point3(p.position()))).collect();
    let at: HashMap<&VertexId, Vec3> = t.vertices.iter().filter_map(|v| Some((&v.id, *points.get(&v.point)?))).collect();
    let surfaces: HashMap<&SurfaceId, usize> = t.surfaces.iter().enumerate().map(|(i, s)| (&s.id, i)).collect();
    let mut turned = vec![];
    for (i, f) in t.faces.iter().enumerate() {
        let Some(&n) = surfaces.get(&f.surface) else { continue };
        let own: Vec<_> = f.loops.stated().filter_map(|l| around.get(l)).flatten().collect();
        // The seam is an edge that the face has twice. Where the file leaves it out, the kernel draws it from rim to rim.
        let place = |c: &&&(&CoedgeId, &EdgeId)| at.get(ends.get(c.1)?.0).copied();
        let mut seen = HashSet::new();
        let mut spots: Vec<Vec3> = own.iter().filter(|c| !seen.insert(c.1)).filter_map(|c| place(&c)).collect();
        if spots.is_empty() { spots = own.iter().filter(|c| ends.get(c.1).is_some_and(|e| e.1)).filter_map(|c| place(&c)).collect(); }
        if spots.is_empty() { continue; }
        let s = match &t.surfaces[n].geometry {
            // A coil has only a rule. The file would be written with it as a spline anyway, which could not be turned then.
            SurfaceGeometry::Procedural { construction, cache: None } => match t.procedural_surfaces.iter().find(|p| p.id == *construction).map(|p| p.definition()) {
                Some(ProceduralSurfaceDefinition::Helix { construction, .. }) => PositiveLength::try_from(1e-6).ok().and_then(|e| helix_surface_nurbs(construction, e).ok()).and_then(|s| turn(&s, &spots)),
                Some(ProceduralSurfaceDefinition::LinearSweep(p)) => pulled(t, p.directrix(), vec3(&p.direction().get()), &spots, &own),
                Some(ProceduralSurfaceDefinition::Extrusion(p)) => pulled(t, p.directrix(), vec3(p.direction().as_raw()), &spots, &own),
                _ => None,
            },

            g => match g.solved() { Some(SolvedSurfaceGeometry::Nurbs(s)) => turn(s, &spots), _ => None },
        };
        let Some(s) = s else { continue };
        turned.push((i, n, s, own.iter().map(|c| c.0.clone()).collect::<Vec<_>>()));
    }
    let mut bare = HashSet::new();
    for (k, (i, n, s, own)) in turned.into_iter().enumerate() {
        let Ok(id) = SurfaceId::mint(format!("exchange:turn:surface#{k}")) else { continue };
        let mut new = t.surfaces[n].clone();
        (new.id, new.geometry) = (id.clone(), SurfaceGeometry::Solved(SolvedSurfaceGeometry::Nurbs(s)));
        t.surfaces.push(new);
        t.faces[i].surface = id;
        bare.extend(own);
    }
    for c in &mut t.coedges { if bare.contains(&c.id) { c.pcurves.clear(); c.use_curve = None; } }
}

/// Edges on closed splines whose knots go on beyond their ends, or that go over the place where the spline begins. A kernel
/// that does not know that the spline goes round would leave it there. Such an edge gets just its own part of the curve.
pub fn edges(t: &mut Topology) {
    let mut own = vec![];
    for (i, e) in t.edges.iter().enumerate() {
        let EdgeCarrier::Bounded(k, r) = &e.carrier else { continue };
        let Some(SolvedCurveGeometry::Nurbs(c)) = t.curves.iter().find(|c| c.id == *k).and_then(|c| c.geometry.solved()) else { continue };
        let Some(c) = Rows::curve(c) else { continue };
        let ([a, b], [low, high]) = (r.endpoints(), c.ends());
        let (all, gap) = (high - low, 1e-9 * (high - low));
        if a >= low - gap && b <= high + gap && c.tight() || b - a > all + gap { continue; }
        let Some(c) = c.closed() else { continue };
        let mut from = low + (a - low).rem_euclid(all);
        if high - from < gap { from = low; }
        let mut c = c.from(from);
        if b - a < all - gap { c = c.cut(from, from + b - a); }
        let range = c.ends();
        own.extend(c.lane().map(|c| (i, c, range)));
    }
    let mut bare = HashSet::new();
    for (i, c, range) in own {
        let (Ok(id), Ok(range)) = (CurveId::mint(format!("exchange:turn:curve#{i}")), ParameterInterval::new(range)) else { continue };
        t.curves.push(Curve { id: id.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Nurbs(c)), parameter_range: None, source_object: None });
        t.edges[i].carrier = EdgeCarrier::Bounded(id, range);
        bare.insert(t.edges[i].id.clone());
    }
    for c in t.coedges.iter_mut().filter(|c| bare.contains(&c.edge)) { c.pcurves.clear(); c.use_curve = None; }
}

/// A closed spline that was pulled, from the seam on and as far as the borders of the face go.
fn pulled(t: &Topology, curve: &CurveId, way: Vec3, spots: &[Vec3], own: &[&(&CoedgeId, &EdgeId)]) -> Option<NurbsSurface> {
    let SolvedCurveGeometry::Nurbs(c) = t.curves.iter().find(|c| c.id == *curve)?.geometry.solved()? else { return None };
    let raw = Rows::curve(c)?;
    let (c, way) = (raw.closed()?, way.normalized()?);
    let [a, b] = c.ends();
    let gap = 1e-9 * (b - a);
    let at = spots.iter().map(|q| c.find(*q, 0, Some(way), spline::WIDE)).collect::<Option<Vec<_>>>()?;
    let there = at.iter().any(|t| *t < a + gap || *t > b - gap);
    if there && raw.tight() { return None; }
    let [low, high] = c.reach(way);
    let mut far = [f64::MAX, f64::MIN];
    for (_, e) in own { for p in crate::mend::run(t, t.edges.iter().find(|x| x.id == **e)?)? { let x = p.dot(way); far = [far[0].min(x), far[1].max(x)]; } }
    let more = 0.1 * (far[1] - far[0]) + 0.1;
    let c = if there { c } else { c.from(*at.first()?) };
    c.pulled(way, far[0] - high - more, far[1] - low + more)
}

/// The surface from the seam on, where one of the `spots` is. Nothing if it begins there already, or if it does not meet itself.
fn turn(s: &NurbsSurface, spots: &[Vec3]) -> Option<NurbsSurface> {
    let raw = [Rows::surface(s, false), Rows::surface(s, true)];
    let shut = [raw[0].closed(), raw[1].closed()];
    if shut.iter().all(Option::is_none) { return None; }
    let closed = [shut[0].is_some(), shut[1].is_some()];
    let [mut a, mut b] = [0, 1].map(|i| shut[i].clone().unwrap_or_else(|| raw[i].clone()));
    let grid = s.control_grid();
    let p = |u: usize, v: usize| point3(grid[u][v]);
    let (nu, nv) = (s.u_count(), s.v_count());
    let (ku, kv): (Vec<f64>, Vec<f64>) = (s.u_knots().iter().copied().collect(), s.v_knots().iter().copied().collect());
    let (du, dv) = (s.u_degree() as usize, s.v_degree() as usize);
    let at = |closed: bool, k: &[f64], d: usize, n: usize| if closed { breaks(k, d, n) } else { vec![0, n - 1] };
    let (us, vs) = (at(closed[0], &ku, du, nu), at(closed[1], &kv, dv, nv));
    let found: Vec<(usize, usize)> = spots.iter().filter_map(|q| us.iter().flat_map(|u| vs.iter().map(move |v| (*u, *v))).find(|c| p(c.0, c.1).dist(*q) < NEAR)).collect();
    // The knot after a pole that the surface goes through is the place where it does.
    let from = |closed: bool, k: &[f64], l: Vec<usize>| if !closed || l.contains(&0) { None } else { l.first().map(|i| k[i + 1]) };
    let mut to = [from(closed[0], &ku, found.iter().map(|c| c.0).collect()), from(closed[1], &kv, found.iter().map(|c| c.1).collect())];
    if found.is_empty() {
        for (i, own, other) in [(0, &a, &raw[1]), (1, &b, &raw[0])] {
            if !closed[i] { continue; }
            // Along the rims of the surface, or anywhere across from them if it was pulled.
            let way = if other.straight() { other.way() } else { None };
            let [x, y] = own.ends();
            let gap = 1e-9 * (y - x);
            let l: Vec<f64> = spots.iter().filter_map(|q| [0, own.width() - 1].iter().find_map(|w| own.find(*q, *w, way, NEAR))).collect();
            if l.iter().all(|t| *t > x + gap && *t < y - gap) { to[i] = l.first().copied(); }
        }
    }
    if to == [None; 2] { return None; }
    if let Some(u) = to[0] { a = a.from(u); }
    b = a.across(&b);
    if let Some(v) = to[1] { b = b.from(v); }
    b.across(&a).first(&b)
}

/// The poles the surface goes through because a knot is there as often as its degree says. Nothing but the start if its ends are loose.
fn breaks(k: &[f64], d: usize, n: usize) -> Vec<usize> {
    let mut l = vec![0];
    if k.len() == n + d + 1 && k[0] == k[d] && k[n] == k[n + d] { l.extend((1..n - 1).filter(|i| k[i + 1] == k[i + d] && k[*i] < k[i + 1] && k[i + 1] < k[n])); }
    l
}
#[cfg(test)]
mod tests {
    use super::*;
    use cadmpeg_ir::geometry::nurbs::{NurbsPoleGrid, NurbsSurfaceAxis};
    use cadmpeg_ir::math::Point3;

    #[test]
    fn begins_at_the_seam() {
        // A square tube, closed in u, whose face has its seam at the third corner.
        let side = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)];
        let rows: Vec<Vec<Point3>> = side.iter().map(|(x, y)| vec![Point3::new(*x, *y, 0.0), Point3::new(*x, *y, 5.0)]).collect();
        let s = NurbsSurface::new(NurbsSurfaceAxis::new(1, vec![0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0], false), NurbsSurfaceAxis::new(1, vec![0.0, 0.0, 1.0, 1.0], false), NurbsPoleGrid::Polynomial { rows }, false).unwrap();
        let t = turn(&s, &[Vec3::new(1.0, 1.0, 0.0)]).unwrap();
        let at = |i: usize| point3(t.pole(i, 0).unwrap());
        assert_eq!((at(0), at(1), at(2), at(4)), (Vec3::new(1.0, 1.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0)));
        assert_eq!(t.u_knots().iter().copied().collect::<Vec<_>>(), [2.0, 2.0, 3.0, 4.0, 5.0, 6.0, 6.0]);
        assert!(turn(&s, &[Vec3::new(0.0, 0.0, 5.0)]).is_none());
        assert!(turn(&s, &[Vec3::new(9.0, 0.0, 5.0)]).is_none());
    }
}

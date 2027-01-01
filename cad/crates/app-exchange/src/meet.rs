//! Edges where two free or round faces meet. SolidWorks keeps only a few points of such an edge, since the two faces say
//! exactly where it runs. Straight lines between the points cut every bend short, by a third of a millimetre in some files,
//! and the faces came out crumpled at such edges. Here the edge gets a smooth curve that lies on both faces.
use crate::sketch::{point3, vec3};
use crate::spline::Rows;
use cadmpeg_ir::brep::Topology;
use cadmpeg_ir::eval::{NurbsSurfaceNearPointCache, admission::EvaluationAdmission, nurbs_surface_parameter_and_partials_near_point_cached};
use cadmpeg_ir::geometry::nurbs::{NurbsCurve, NurbsSurface};
use cadmpeg_ir::geometry::{Curve, CurveGeometry, SolvedCurveGeometry, SolvedSurfaceGeometry};
use cadmpeg_ir::ids::CurveId;
use cadmpeg_ir::math::{Point2, Point3};
use cadmpeg_ir::scalar::ParameterInterval;
use cadmpeg_ir::topology::EdgeCarrier;
use kern_math::Vec3;
use rayon::prelude::*;
use std::collections::HashMap;

/// So far beside a face the middle between two points may be, and the curve in the end.
const FINE: f64 = 1e-5;
/// So near the points themselves have to be to both faces. Else the file means something else with them.
const SURE: f64 = 1e-3;

fn pos(v: Vec3) -> Point3 { Point3 { x: v.x, y: v.y, z: v.z } }

/// A face to look for the nearest place on.
pub enum Side<'a> { Plain(&'a SolvedSurfaceGeometry), Free(&'a NurbsSurface, Box<NurbsSurfaceNearPointCache<'a>>, Option<Point2>) }
impl<'a> Side<'a> {
    pub fn of(s: &'a SolvedSurfaceGeometry) -> Self { match s { SolvedSurfaceGeometry::Nurbs(n) => Self::Free(n, Box::new(NurbsSurfaceNearPointCache::new(n)), None), s => Self::Plain(s) } }
    /// The nearest place, and the direction away from the face there.
    pub fn near(&mut self, p: Vec3) -> Option<(Vec3, Vec3)> {
        match self {
            Self::Plain(s) => { let q = s.nearest_point(pos(p))?; Some((point3(q), vec3(s.normal_at(q.get())?.as_raw()))) }
            Self::Free(_, c, seed) => {
                // (from the place before first, and from anywhere if that leads astray)
                let mut best: Option<(Vec3, Vec3, Point2)> = None;
                for from in [*seed, None] {
                    if from.is_none() && best.is_some_and(|b| b.0.dist(p) < SURE) { break; }
                    let Some((at, q, Some([u, v]))) = nurbs_surface_parameter_and_partials_near_point_cached(EvaluationAdmission::Standard, c, pos(p), from).ok()? else { continue };
                    let Some(n) = vec3(&u.get()).cross(vec3(&v.get())).normalized() else { continue };
                    if best.is_none_or(|b| point3(q).dist(p) < b.0.dist(p)) { best = Some((point3(q), n, at.get())); }
                }
                let (q, n, at) = best?;
                *seed = Some(at);
                Some((q, n))
            }
        }
    }
}

/// Where both faces are, across from `p`: it moves only square to `way`.
fn meet(l: &mut [Side; 2], p: Vec3, way: Vec3, reach: f64) -> Option<Vec3> {
    let mut x = p;
    for _ in 0..40 {
        let [a, b] = { let [a, b] = l; [a.near(x)?, b.near(x)?] };
        let flat = |(q, n): (Vec3, Vec3)| { let m = n - way * n.dot(way); (m, (q - x).dot(n), q.dist(x)) };
        let ((m, f, d), (n, g, e)) = (flat(a), flat(b));
        if d.max(e) < 1e-8 { return Some(x); }
        // Both distances at once. Faces that touch each other have hardly two directions there: then a little less is asked for.
        let (aa, bb, ab) = (m.dot(m) + 1e-9, n.dot(n) + 1e-9, m.dot(n));
        let det = aa * bb - ab * ab;
        if det <= 0.0 { return None; }
        let step = m * ((f * bb - g * ab) / det) + n * ((g * aa - f * ab) / det);
        let long = step.norm();
        if !long.is_finite() { return None; }
        x = x + step * (reach / long.max(reach));
        if x.dist(p) > reach { return None; }
        if long < 1e-9 { break; }
    }
    let [a, b] = l;
    (a.near(x)?.0.dist(x).max(b.near(x)?.0.dist(x)) < 0.1 * FINE).then_some(x)
}

/// A smooth way through some points, by its number from 0 to 1.
struct Smooth { t: Vec<f64>, p: Vec<Vec3>, d: Vec<Vec3> }
impl Smooth {
    fn new(p: Vec<Vec3>) -> Option<Self> {
        let mut t = vec![0.0];
        for w in p.windows(2) { t.push(t[t.len() - 1] + w[0].dist(w[1])); }
        let all = t[t.len() - 1];
        if all < 1e-6 { return None; }
        for x in &mut t { *x /= all; }
        let n = p.len();
        let slope = |i: usize| (p[i + 1] - p[i]) / (t[i + 1] - t[i]);
        let inner = |i: usize| { let (h, k) = (t[i] - t[i - 1], t[i + 1] - t[i]); (slope(i - 1) * k + slope(i) * h) / (h + k) };
        let d = (0..n).map(|i| if n == 2 { slope(0) } else if i == 0 { slope(0) * 2.0 - inner(1) } else if i == n - 1 { slope(n - 2) * 2.0 - inner(n - 2) } else { inner(i) }).collect();
        Some(Self { t, p, d })
    }
    fn at(&self, x: f64) -> (Vec3, Vec3) {
        let i = self.t.partition_point(|t| *t <= x).clamp(1, self.t.len() - 1) - 1;
        let h = self.t[i + 1] - self.t[i];
        let s = (x - self.t[i]) / h;
        let (a, b, u, v) = (self.p[i], self.p[i + 1], self.d[i] * h, self.d[i + 1] * h);
        let q = s * s;
        (a * (1.0 + q * (2.0 * s - 3.0)) + b * (q * (3.0 - 2.0 * s)) + u * (s * (1.0 - s) * (1.0 - s)) + v * (q * (s - 1.0)),
         (b - a) * (6.0 * s * (1.0 - s)) + u * (1.0 - 4.0 * s + 3.0 * q) + v * (3.0 * q - 2.0 * s))
    }
    /// The same as a spline.
    fn spline(&self) -> Option<NurbsCurve> {
        let n = self.p.len();
        let mut k = vec![0.0; 4];
        for t in &self.t[1..n - 1] { k.extend([*t; 2]); }
        k.extend([1.0; 4]);
        let mut p = vec![self.p[0]];
        for i in 0..n - 1 { let h = (self.t[i + 1] - self.t[i]) / 3.0; p.extend([self.p[i] + self.d[i] * h, self.p[i + 1] - self.d[i + 1] * h]); }
        p.push(self.p[n - 1]);
        NurbsCurve::from_lanes(3, k, p.into_iter().map(pos).collect(), None, false).ok()
    }
}

/// How far a place is from the farther one of both faces.
fn off(l: &mut [Side; 2], x: Vec3) -> Option<f64> { let [a, b] = l; Some(a.near(x)?.0.dist(x).max(b.near(x)?.0.dist(x))) }
/// How far a curve runs beside them.
fn runs(l: &mut [Side; 2], c: &NurbsCurve) -> Option<f64> {
    let k: Vec<f64> = c.knots().iter().copied().collect();
    let (a, b) = (k[0], k[k.len() - 1]);
    let mut far = 0.0f64;
    for i in 0..=64 { far = far.max(off(l, crate::mend::on(c, &k, a + (b - a) * f64::from(i) / 64.0)?)?); }
    Some(far)
}

/// The rim of a face, where all these points lie on it. A round that runs smoothly into the face beside it ends there, and
/// looking for the place where the two meet would find nothing certain.
fn rim(l: &mut [Side; 2], p: &[Vec3], before: f64) -> Option<NurbsCurve> {
    for side in 0..2 {
        let Side::Free(s, cache, _) = &mut l[side] else { continue };
        let s: &NurbsSurface = s;
        let uv: Vec<[f64; 2]> = p.iter().map(|x| nurbs_surface_parameter_and_partials_near_point_cached(EvaluationAdmission::Standard, cache, pos(*x), None).ok()?.map(|q| { let q = q.0.get(); [q.u, q.v] })).collect::<Option<_>>()?;
        let rows = [Rows::surface(s, false), Rows::surface(s, true)];
        for d in 0..2 {
            let [lo, hi] = rows[d].ends();
            let Some(end) = [lo, hi].into_iter().find(|e| uv.iter().all(|q| (q[d] - e).abs() < 1e-5 * (hi - lo))) else { continue };
            // (once around a closed face it is not clear which way)
            let along = |a: usize, b: usize| uv.windows(2).all(|w| w[a][1 - d] < w[b][1 - d]);
            let up = along(0, 1);
            if !up && !along(1, 0) { continue; }
            let (from, to) = (uv[0][1 - d], uv[uv.len() - 1][1 - d]);
            let Some(mut c) = rows[d].line(&rows[1 - d], end).and_then(|c| Rows::curve(&c)?.cut(from.min(to), from.max(to)).lane()) else { continue };
            if !up { c.reverse_parameterization(); }
            if runs(l, &c)? < 0.5 * before { return Some(c); }
            break;
        }
    }
    None
}

/// The curve on both faces through these points, if straight lines between them are not good enough.
fn curve(l: &mut [Side; 2], p: Vec<Vec3>) -> Option<NurbsCurve> {
    let mut before = 0.0f64;
    for w in p.windows(2) { before = before.max(off(l, (w[0] + w[1]) * 0.5)?); }
    if before < FINE { return None; }
    if let Some(c) = rim(l, &p, before) { return Some(c); }
    let mut on = 0.0f64;
    for x in &p { on = on.max(off(l, *x)?); }
    if on < SURE && let Some(c) = both(l, p.clone()) { return Some(c); }
    // At least it bends evenly from point to point.
    let c = Smooth::new(p)?.spline()?;
    (runs(l, &c)? < 0.5 * before).then_some(c)
}
/// The curve where both faces are, from the first of these points to the last.
fn both(l: &mut [Side; 2], p: Vec<Vec3>) -> Option<NurbsCurve> {
    let ends = [p[0], p[p.len() - 1]];
    let s = Smooth::new(p)?;
    let size = s.p.windows(2).map(|w| w[0].dist(w[1])).fold(0.0, f64::max);
    let mut known: HashMap<u64, Vec3> = HashMap::new();
    let mut at = |x: f64| -> Option<Vec3> {
        if x <= 0.0 { return Some(ends[0]); }
        if x >= 1.0 { return Some(ends[1]); }
        if let Some(p) = known.get(&x.to_bits()) { return Some(*p); }
        let (p, way) = s.at(x);
        let q = meet(l, p, way.normalized()?, size)?;
        known.insert(x.to_bits(), q);
        Some(q)
    };
    let mut last = None;
    for n in [17, 33, 65, 129, 257] {
        let step = |i: f64| i / (n - 1) as f64;
        let k = crate::mend::knots(n);
        let q = crate::mend::through(&k, (0..n).map(|i| at(step(i as f64))).collect::<Option<_>>()?)?;
        let c = NurbsCurve::from_lanes(3, k.clone(), q.into_iter().map(pos).collect(), None, false).ok()?;
        // Halfway between its points it has to be right too.
        let mut far = 0.0f64;
        for i in 0..n - 1 { let t = step(i as f64 + 0.5); far = far.max(at(t)?.dist(crate::mend::on(&c, &k, t)?)); }
        if far < 0.1 * FINE { return Some(c); }
        if last.as_ref().is_none_or(|(f, _)| far < *f) { last = Some((far, c)); }
    }
    last.filter(|(far, _)| *far < 10.0 * FINE).map(|l| l.1)
}

/// The points of a curve that is only straight lines, each with its number.
fn lines(c: &SolvedCurveGeometry) -> Option<Vec<(f64, Vec3)>> {
    match c {
        SolvedCurveGeometry::Polyline(l) => Some((0..l.point_count()).map(|i| Some((l.parameter_at(i).map_or(i as f64, |t| t.get()), point3(l.point_at(i)?)))).collect::<Option<_>>()?),
        SolvedCurveGeometry::Nurbs(c) if c.degree() == 1 => { let (k, p) = (c.knots(), c.pole_rows()); (0..k.len().checked_sub(2)?).map(|i| Some((k[i + 1], point3(p.point_at(i)?)))).collect() }
        _ => None,
    }
}
fn between(l: &[(f64, Vec3)], t: f64) -> Option<Vec3> {
    let i = l.partition_point(|x| x.0 <= t).clamp(1, l.len().checked_sub(1)?);
    let ((a, p), (b, q)) = (*l.get(i - 1)?, *l.get(i)?);
    if b > a { Some(p + (q - p) * ((t - a) / (b - a))) } else { None }
}

/// Gives the edges of a body that are only lines through a few points the curves that their faces ask for.
pub fn edges(t: &mut Topology) {
    let surfaces: HashMap<_, _> = t.surfaces.iter().map(|s| (&s.id, s)).collect();
    let curves: HashMap<_, _> = t.curves.iter().map(|c| (&c.id, c)).collect();
    let faces: HashMap<_, _> = t.faces.iter().map(|f| (&f.id, &f.surface)).collect();
    let loops: HashMap<_, _> = t.loops.iter().map(|l| (&l.id, &l.face)).collect();
    let mut beside: HashMap<_, Vec<_>> = HashMap::new();
    for c in &t.coedges { if let Some(s) = loops.get(&c.owner_loop).and_then(|f| faces.get(*f)) { beside.entry(&c.edge).or_default().push(*s); } }
    let made: Vec<(usize, NurbsCurve)> = t.edges.par_iter().enumerate().filter_map(|(i, e)| {
        let l = lines(curves.get(e.curve()?)?.geometry.solved()?)?;
        let [a, b] = beside.get(&e.id)?[..] else { return None };
        if a == b { return None; }
        let sides = [a, b].map(|s| surfaces.get(s).and_then(|s| s.geometry.solved()));
        let [Some(a), Some(b)] = sides else { return None };
        if matches!((a, b), (SolvedSurfaceGeometry::Plane(_), SolvedSurfaceGeometry::Plane(_))) { return None; }
        // The points between its ends, from its start on.
        let range = match &e.carrier { EdgeCarrier::Bounded(_, r) => r.endpoints(), _ => [l.first()?.0, l.last()?.0] };
        let ends = e.ends.as_ref()?;
        let ends = [crate::slit::place(t, &ends.start)?, crate::slit::place(t, &ends.end)?];
        let mut p = vec![ends[0]];
        p.extend(l.iter().filter(|x| x.0 > range[0] && x.0 < range[1]).map(|x| x.1));
        p.push(ends[1]);
        p.dedup_by(|a, b| a.dist(*b) < 1e-6);
        // (whichever way the file counts, start is start)
        if between(&l, range[0])?.dist(ends[0]) > SURE || between(&l, range[1])?.dist(ends[1]) > SURE { return None; }
        Some((i, curve(&mut [Side::of(a), Side::of(b)], p)?))
    }).collect();
    for (i, c) in made {
        let (Ok(id), Ok(range)) = (CurveId::mint(format!("exchange:meet:curve#{i}")), ParameterInterval::new([c.knots().first().copied().unwrap_or(0.0), c.knots().last().copied().unwrap_or(1.0)])) else { continue };
        t.curves.push(Curve { id: id.clone(), geometry: CurveGeometry::Solved(SolvedCurveGeometry::Nurbs(c)), parameter_range: None, source_object: None });
        t.edges[i].carrier = EdgeCarrier::Bounded(id, range);
        let edge = t.edges[i].id.clone();
        for c in t.coedges.iter_mut().filter(|c| c.edge == edge) { c.pcurves.clear(); c.use_curve = None; }
    }
}

#[cfg(test)]
mod tests {
    use crate::slit::tests::{cap, sound};
    use std::f64::consts::PI;

    /// The rim of a cone, kept as eight straight lines on each side.
    #[test]
    fn straight_pieces_become_round() {
        let rim = |id: usize, at: f64| {
            let p: String = (0..=8).map(|i| { let w = at + PI * f64::from(i) / 8.0; format!("#{}=CARTESIAN_POINT('',({:.12},{:.12},0.));\n", id * 10 + i as usize, 3.0 * w.cos(), 3.0 * w.sin()) }).collect();
            let l: Vec<String> = (0..=8).map(|i| format!("#{}", id * 10 + i)).collect();
            format!("{p}#{id}=B_SPLINE_CURVE_WITH_KNOTS('',1,({}),.UNSPECIFIED.,.F.,.F.,(2,1,1,1,1,1,1,1,2),(0.,1.,2.,3.,4.,5.,6.,7.,8.),.UNSPECIFIED.);\n", l.join(","))
        };
        let t = cap("#27=CONICAL_SURFACE('',#11,3.,0.7853981633974483);\n#28=ADVANCED_FACE('',TIPS,#27,.T.);", &(rim(18, 0.0) + &rim(98, PI)), Some(3.0));
        // Straight pieces would lose a fortieth part.
        let v = sound(&t);
        assert!((v - 9.0 * PI).abs() < 1e-3, "{v}");
    }
}

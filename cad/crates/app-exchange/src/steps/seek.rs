//! Planes that a SolidWorks file does not name in a way that can be read. SolidWorks draws by a fixed rule: the middle of a
//! sketch is the middle of the part, put down square on the plane, and up is up. So every flat face allows one place for each
//! of its sides, and the edges of the solid show which of them the drawing was made on.
use ecad_say::say;
use super::*;
use cadmpeg_ir::design::construction::InputReference;
use cadmpeg_ir::design::ops::sketch::Sketch as Paper;

/// The axes of a sketch on a plane that looks along `n`.
fn rule(n: Vec3) -> (Vec3, Vec3) {
    let x = Vec3::Y.cross(n).normalized().filter(|_| n.y.abs() < 1.0 - 1e-9).unwrap_or(Vec3::X);
    (x, n.cross(x))
}
fn place(o: Vec3, n: Vec3) -> Option<FrameValue> {
    let (x, y) = rule(n);
    let clean = |v: Vec3| Vec3::new(v.x + 0.0, v.y + 0.0, v.z + 0.0);
    Some(FrameValue { origin: cadmpeg_ir::scalar::FinitePoint3::new(raw(clean(n * o.dot(n))))?, x_axis: unit(clean(x))?, y_axis: unit(clean(y))?, z_axis: unit(clean(n))? })
}
/// How far a point is from a line of points.
fn away(p: Vec3, t: &[Vec3]) -> f64 { t.windows(2).map(|w| { let d = w[1] - w[0]; let k = if d.norm2() > 0.0 { ((p - w[0]).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; (w[0] + d * k).dist(p) }).fold(f64::INFINITY, f64::min) }

/// The round wall of a hole.
pub(super) struct Wall { pub o: Vec3, pub axis: Vec3, rim: Vec<Vec3> }
impl Wall {
    fn same(&self, b: &Wall) -> bool { self.axis.cross(b.axis).norm() < 1e-7 && (self.o - b.o).cross(b.axis).norm() < 1e-5 }
    /// How far along `d` it begins.
    pub fn begin(&self, d: Vec3) -> f64 { self.rim.iter().map(|p| p.dot(d)).fold(f64::INFINITY, f64::min) }
}

impl Maker<'_> {
    /// Whether the place of a sketch is not in the file, or is one that SolidWorks would never use.
    pub(super) fn shaky(&self, k: &Paper) -> bool {
        let SketchPlane::Placed(c) = &k.plane else { return false };
        if !k.id.to_string().starts_with("sldprt") || !c.inputs.iter().any(|i| matches!(&i.reference, Some(InputReference::Picks(s)) if matches!(s.picks, Picks::Unread))) { return false; }
        let Some(f) = &c.resolved else { return true };
        let (x, y) = rule(vec3(f.z_axis.as_raw()));
        x.dist(vec3(f.x_axis.as_raw())) > 1e-6 || y.dist(vec3(f.y_axis.as_raw())) > 1e-6
    }

    /// The plane on which most of a drawing lies on edges of the solid that came out of it.
    pub(super) fn guess(&self, id: &SketchId) -> Option<FrameValue> {
        let want = self.ahead.as_ref()?;
        // Points along everything that is drawn, in the drawing.
        let mut dots: Vec<(f64, f64)> = vec![];
        for e in self.ir.design.sketch_entities.iter().filter(|e| e.sketch == *id && e.construction != Some(true)) {
            let mut round = |c: cadmpeg_ir::math::Point2, r: f64, a: f64, b: f64, n: u32| for i in 0..n { let w = a + (b - a) * (f64::from(i) + 0.5) / f64::from(n); dots.push((c.u + r * w.cos(), c.v + r * w.sin())); };
            match e.definition.solved_curve() {
                Some(PlanarCurve::Line { start, end }) => { let (a, b) = (start.get(), end.get()); for k in [0.02, 0.35, 0.65, 0.98] { dots.push((a.u + (b.u - a.u) * k, a.v + (b.v - a.v) * k)); } }
                Some(PlanarCurve::Circle { center, radius }) => round(center.get(), radius.get(), 0.0, std::f64::consts::TAU, 6),
                Some(PlanarCurve::Arc { center, radius, start, end }) => { let (a, mut b) = (start.get(), end.get()); if b <= a { b += std::f64::consts::TAU; } round(center.get(), radius.get(), a, b, 4); }
                _ => {}
            }
        }
        if dots.is_empty() { return None; }
        // The faces that were there before come first: that is what people draw on.
        let mut planes: Vec<(Vec3, Vec3, bool)> = [Vec3::Z, Vec3::Y, Vec3::X].map(|n| (Vec3::ZERO, n, true)).to_vec();
        planes.extend(self.planes.values().map(|p| (p.1, p.2, true)));
        for (b, old) in self.built.bodies.iter().map(|b| (&b.body, true)).chain(want.iter().map(|w| (&w.body, false))) {
            for l in lies(b).unwrap_or_default() { if let Sits::Plane { o, n } = l.sits && !planes.iter().any(|p| p.1.cross(n).norm() < 1e-7 && (p.0 - o).dot(n).abs() < 1e-6) { planes.push((o, n, old)); } }
        }
        let edges: Vec<Vec<Vec3>> = want.iter().flat_map(|w| (0..w.body.edges().map_or(0, |e| e.len())).map(|i| trace(&w.body, i))).filter(|t| !t.is_empty()).collect();
        let score = |(o, n, old): &(Vec3, Vec3, bool)| -> Vec<(usize, bool, Vec3, Vec3)> {
            let near: Vec<&Vec<Vec3>> = edges.iter().filter(|t| t.iter().all(|p| (*p - *o).dot(*n).abs() < 1e-5)).collect();
            if near.is_empty() { return vec![]; }
            [*n, -*n].into_iter().map(|n| {
                let ((x, y), m) = (rule(n), n * o.dot(n));
                // Bent edges are held against straight pieces, so they may be off by a little.
                let hits = dots.iter().filter(|d| { let p = m + x * d.0 + y * d.1; near.iter().any(|t| away(p, t) < if t.len() > 2 { 0.02 * t[0].dist(t[1]).max(0.01) } else { 1e-4 }) }).count();
                (hits, *old, *o, n)
            }).collect()
        };
        let mut all: Vec<_> = planes.par_iter().flat_map_iter(score).collect();
        all.sort_by_key(|a| std::cmp::Reverse((a.0, a.1)));
        let best = all.first().filter(|b| b.0 * 2 > dots.len())?;
        place(best.2, best.3)
    }

    /// What the report says about a drawing.
    pub(super) fn drawn(s: &Sit) -> How {
        if !s.drawn.missing.is_empty() { How::Partly(String::from(say!("The drawing has {}, which sketches here do not have.", s.drawn.missing.join(" and ")))) }
        else if s.drawn.left > 0 { How::Partly(String::from(say!("{} of its {} rules and sizes was left out; the shape is the same.|{} of its {} rules and sizes were left out; the shape is the same.", s.drawn.left, s.drawn.left + s.drawn.kept))) }
        else { How::Same }
    }

    /// Places for the middles of holes: round walls of this size that the solid has only afterwards.
    pub(super) fn bored(&self, dia: f64, want: Option<&[Solid]>) -> Vec<Wall> {
        let round = |b: &kern_occt::Body| -> Vec<Wall> { lies(b).unwrap_or_default().iter().filter_map(|l| if let Sits::Cylinder { o, axis, r } = l.sits && (r * 2.0 - dia).abs() < 1e-5 { Some(Wall { o, axis, rim: l.rim.clone() }) } else { None }).collect() };
        let old: Vec<Wall> = self.built.bodies.iter().flat_map(|b| round(&b.body)).collect();
        let mut new: Vec<Wall> = vec![];
        for c in want.unwrap_or_default().iter().flat_map(|w| round(&w.body)) {
            if old.iter().any(|k| k.same(&c)) { continue; }
            // The two halves of a round wall are one.
            match new.iter_mut().find(|k| k.same(&c)) { Some(k) => k.rim.extend(c.rim), None => new.push(c) }
        }
        if new.is_empty() && std::env::var_os("EXCHANGE_LOUD").is_some() {
            let all = |b: &kern_occt::Body| { let mut l: Vec<i64> = lies(b).unwrap_or_default().iter().filter_map(|l| if let Sits::Cylinder { r, .. } = l.sits { Some((r * 2e4).round() as i64) } else { None }).collect(); l.sort(); l };
            println!("no wall of {dia}: before {:?} after {:?}", self.built.bodies.iter().map(|b| all(&b.body)).collect::<Vec<_>>(), want.unwrap_or_default().iter().map(|w| all(&w.body)).collect::<Vec<_>>());
        }
        new
    }
    /// A face that is only named by its number, as a plane: a point and where it looks.
    pub(super) fn numbered(&self, p: &Picked) -> Option<(Vec3, Vec3)> {
        p.resolved.iter().flatten().find_map(|r| {
            let EntityRef::Face(id) = r else { return None };
            let g = &self.ir.geometry;
            let s = &g.faces.iter().find(|f| f.id == *id)?.surface;
            let cadmpeg_ir::geometry::SurfaceGeometry::Solved(s) = &g.surfaces.iter().find(|q| q.id == *s)?.geometry else { return None };
            flat_surface(s)
        })
    }
}
fn flat_surface(s: &cadmpeg_ir::geometry::SolvedSurfaceGeometry) -> Option<(Vec3, Vec3)> { if let cadmpeg_ir::geometry::SolvedSurfaceGeometry::Plane(s) = s { Some((point3(s.origin()), vec3(s.frame().axis().as_raw()))) } else { None } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawings_stand_upright() {
        // As they are in files of SolidWorks, for all six sides and a slanted one.
        for (n, x, y) in [(Vec3::Z, Vec3::X, Vec3::Y), (-Vec3::Z, -Vec3::X, Vec3::Y), (Vec3::Y, Vec3::X, -Vec3::Z), (-Vec3::Y, Vec3::X, Vec3::Z), (Vec3::X, -Vec3::Z, Vec3::Y), (-Vec3::X, Vec3::Z, Vec3::Y), (Vec3::new(0.8, 0.6, 0.0), -Vec3::Z, Vec3::new(-0.6, 0.8, 0.0))] {
            let (a, b) = rule(n);
            assert!(a.dist(x) < 1e-12 && b.dist(y) < 1e-12, "{n:?}: {a:?} {b:?}");
        }
    }
}

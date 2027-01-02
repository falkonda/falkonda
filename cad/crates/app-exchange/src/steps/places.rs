//! Where things are. A file often names a place instead of giving its numbers: the YZ plane, a line of a sketch, the axis of a hole.
use ecad_say::word;
use super::*;
use cadmpeg_ir::design::construction::{Construction, ConstructionKind, InputReference, kinds};
use cadmpeg_ir::design::selection::PrincipalEntity as P;

type Line = (Vec3, Vec3);

fn named_plane(e: P) -> Option<Line> { match e { P::XyPlane | P::Frame => Some((Vec3::ZERO, Vec3::Z)), P::XzPlane => Some((Vec3::ZERO, Vec3::Y)), P::YzPlane => Some((Vec3::ZERO, Vec3::X)), _ => None } }
fn named_axis(e: P) -> Option<Line> { match e { P::XAxis => Some((Vec3::ZERO, Vec3::X)), P::YAxis => Some((Vec3::ZERO, Vec3::Y)), P::ZAxis => Some((Vec3::ZERO, Vec3::Z)), _ => None } }
/// What a place is made from.
pub(super) fn picks<K: ConstructionKind>(c: &Construction<K>) -> impl Iterator<Item = &Picked> { c.inputs.iter().filter_map(|i| if let Some(InputReference::Picks(s)) = &i.reference { Some(target(s)) } else { None }).flatten() }
/// One of the planes, axes or the middle that every part has.
pub(super) fn given<K: ConstructionKind>(c: &Construction<K>) -> bool { c.resolved.is_none() && picks(c).next().is_some() && picks(c).all(|p| matches!(p.target, PickTarget::Principal { .. })) }

/// Whether SolidWorks calls a step that nothing more is known of a plane, in the languages it was seen in.
pub(super) fn a_plane(kind: &str) -> bool { matches!(kind.rsplit(':').next(), Some("基准面" | "Plane" | "Ebene" | "RefPlane")) }
/// The three planes that every part of SolidWorks starts with, by the names they have there.
pub(super) fn by_name(name: &str) -> Option<Line> {
    named_plane(match name {
        "Front Plane" | "Front" | "前视基准面" | "Ebene vorne" | "Vorne" => P::XyPlane,
        "Top Plane" | "Top" | "上视基准面" | "Ebene oben" | "Oben" => P::XzPlane,
        "Right Plane" | "Right" | "右视基准面" | "Ebene rechts" | "Rechts" => P::YzPlane,
        _ => return None,
    })
}

impl Maker<'_> {
    /// A flat place that a pick stands for: a point of it and where it looks.
    pub(super) fn flat_pick(&self, p: &Picked) -> Option<Line> {
        let told = match &p.target {
            PickTarget::Datum { feature, .. } => self.planes.get(feature).map(|p| (p.1, p.2)),
            PickTarget::Principal { entity, .. } => named_plane(*entity),
            PickTarget::SketchFrame { sketch, entity } => self.sketch_plane(sketch).and_then(|f| {
                let (x, y, z) = (vec3(f.x_axis.as_raw()), vec3(f.y_axis.as_raw()), vec3(f.z_axis.as_raw()));
                Some((point3(f.origin), match entity { P::XyPlane | P::Frame => z, P::XzPlane => y, P::YzPlane => x, _ => return None }))
            }),
            PickTarget::Sketch(s) => self.sketch_plane(s).map(|f| (point3(f.origin), vec3(f.z_axis.as_raw()))),
            _ => None,
        };
        told.or_else(|| match p.witness.as_ref()?.surface.as_ref()? { InlineSurface::Plane(s) => Some((point3(s.origin()), vec3(s.frame().axis().as_raw()))), _ => None })
            .or_else(|| { let w = p.witness.as_ref().filter(|w| w.curves.is_empty() && w.surface.is_none())?; Some((point3(w.point?), vec3(w.direction.as_ref()?.as_raw()))) })
    }
    fn sketch_plane(&self, id: &SketchId) -> Option<FrameValue> { match &self.ir.design.sketches.iter().find(|s| s.id == *id)?.plane { SketchPlane::Placed(c) => c.resolved.clone(), _ => None } }
    /// A line that a pick stands for.
    pub(super) fn line_pick(&self, p: &Picked) -> Option<Line> {
        let told = match &p.target {
            PickTarget::Datum { feature, .. } => self.axes.get(feature).copied().or_else(|| self.planes.get(feature).map(|p| (p.1, p.2))),
            PickTarget::Principal { entity, .. } => named_axis(*entity).or_else(|| named_plane(*entity)),
            PickTarget::SketchFrame { sketch, entity } => self.sketch_plane(sketch).and_then(|f| Some((point3(f.origin), match entity { P::XAxis => vec3(f.x_axis.as_raw()), P::YAxis => vec3(f.y_axis.as_raw()), P::ZAxis | P::XyPlane | P::Frame => vec3(f.z_axis.as_raw()), _ => return None }))),
            PickTarget::SketchEntity(e) => {
                let e = self.ir.design.sketch_entities.iter().find(|q| q.id == *e)?;
                let f = self.sketch_plane(&e.sketch)?;
                let at = |u: f64, v: f64| point3(f.origin) + vec3(f.x_axis.as_raw()) * u + vec3(f.y_axis.as_raw()) * v;
                match e.definition.solved_curve()? {
                    PlanarCurve::Line { start, end } => { let (a, b) = (at(start.get().u, start.get().v), at(end.get().u, end.get().v)); Some((a, (b - a).normalized()?)) }
                    PlanarCurve::Circle { center, .. } | PlanarCurve::Arc { center, .. } | PlanarCurve::Ellipse { center, .. } => Some((at(center.get().u, center.get().v), vec3(f.z_axis.as_raw()))),
                    _ => None,
                }
            }
            _ => None,
        };
        told.or_else(|| {
            let w = p.witness.as_ref()?;
            match w.surface.as_ref() {
                Some(InlineSurface::Cylinder(s)) => return Some((point3(s.origin()), vec3(s.frame().axis().as_raw()))),
                Some(InlineSurface::Plane(s)) => return Some((point3(s.origin()), vec3(s.frame().axis().as_raw()))),
                _ => {}
            }
            Some((point3(w.point?), vec3(w.direction.as_ref()?.as_raw())))
        })
    }
    pub(super) fn flat_of(&self, c: &Construction<kinds::Plane>) -> Option<Line> { c.resolved.as_ref().map(|p| (point3(p.origin), vec3(p.normal.as_raw()))).or_else(|| picks(c).find_map(|p| self.flat_pick(p))) }
    pub(super) fn axis_of(&self, c: &Construction<kinds::Axis>) -> Option<Line> { c.resolved.as_ref().map(|a| (point3(a.origin), vec3(a.direction.as_raw()))).or_else(|| picks(c).find_map(|p| self.line_pick(p))) }
    pub(super) fn way_of(&self, c: &Construction<kinds::Direction>) -> Option<Vec3> { c.resolved.as_ref().map(|d| vec3(d.as_raw())).or_else(|| picks(c).find_map(|p| self.line_pick(p)).map(|l| l.1)) }

    /// A line to turn around or go along that the part knows, and the way it looks. If there is none, one is drawn.
    pub(super) fn turner(&mut self, o: Vec3, d: Vec3, only_way: bool) -> Option<(Axis, f64)> {
        let d = d.normalized()?;
        for (a, v) in [(Axis::X, Vec3::X), (Axis::Y, Vec3::Y), (Axis::Z, Vec3::Z)] { if v.cross(d).norm() < 1e-9 && (only_way || o.cross(d).norm() < 1e-7) { return Some((a, v.dot(d).signum())); } }
        if !only_way {
            for b in &self.built.bodies { for (i, l) in lies(&b.body).unwrap_or_default().iter().enumerate() {
                if let Sits::Cylinder { o: q, axis, .. } = l.sits && axis.cross(d).norm() < 1e-7 && (q - o).cross(d).norm() < 1e-6 && let Some(Pick::Face(f)) = pick_face(b, i) { return Some((Axis::Face(f), axis.dot(d).signum())); }
            } }
        }
        let side = d.cross(if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalized()?;
        let (on, frame) = self.on(o, side)?;
        let (a, u) = (frame.to_local(o), frame.dir_to_local(d));
        let mut s = Sketch::new();
        let (p, q) = (s.add_point(Point2::new(a.x, a.y)).ok()?, s.add_point(Point2::new(a.x + u.x * 10.0, a.y + u.y * 10.0)).ok()?);
        let l = s.line(p, q).ok()?;
        s.set_help(l, true);
        for p in [p, q] { s.set_fixed(p, true); }
        let step = self.helper(word!("Axis"), Does::Sketch(st::Sketch { on, draw: st::Drawing(s), ..Default::default() }))?;
        self.spare(step);
        Some((Axis::Line((step, l.number())), 1.0))
    }
    /// All lines that something could turn around, for when a file does not say which one it was.
    pub(super) fn turners(&self) -> Vec<Line> {
        let mut v: Vec<Line> = vec![];
        let mut put = |l: Line| if !v.iter().any(|q| q.1.cross(l.1).norm() < 1e-9 && (q.0 - l.0).cross(l.1).norm() < 1e-6) { v.push(l); };
        for e in self.ir.design.sketch_entities.iter().filter(|e| self.sits.contains_key(&e.sketch)) {
            if let Some(PlanarCurve::Circle { center, .. } | PlanarCurve::Arc { center, .. }) = e.definition.solved_curve() && let Some(f) = self.sketch_plane(&e.sketch) { put((point3(f.origin) + vec3(f.x_axis.as_raw()) * center.get().u + vec3(f.y_axis.as_raw()) * center.get().v, vec3(f.z_axis.as_raw()))); }
        }
        for b in &self.built.bodies { for l in lies(&b.body).unwrap_or_default() { if let Sits::Cylinder { o, axis, .. } = l.sits { put((o, axis)); } } }
        v.reverse();
        v.extend([Vec3::Z, Vec3::X, Vec3::Y].map(|d| (Vec3::ZERO, d)));
        v
    }
}

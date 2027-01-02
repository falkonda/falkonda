//! What a drawing is made from: bodies as triangles that know their faces, and edges that know what they are.

use kern_math::{Transform, Vec3};

/// What a face lies on, exactly.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sits {
    Plane { o: Vec3, n: Vec3 },
    Cylinder { o: Vec3, axis: Vec3, r: f64 },
    /// `axis` leads from the tip into the cone; `half` is the angle between it and the side.
    Cone { tip: Vec3, axis: Vec3, half: f64 },
    Sphere { o: Vec3, r: f64 },
    Torus { o: Vec3, axis: Vec3, major: f64, minor: f64 },
    #[default]
    Other,
}

/// A thread in a hole or on a shaft. The shape itself is a plain cylinder, so somebody has to say it.
#[derive(Clone, Debug, PartialEq)]
pub struct Thread {
    /// As it is written: `M4` or `M10×1`.
    pub name: String,
    /// The outer diameter, 4 for M4.
    pub d: f64,
    /// How deep it is cut. Without a number it runs through the whole face.
    pub depth: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    /// The name the app has for it. It should stay the same when the solid changes; several faces may share one, then the place decides.
    pub id: u64,
    pub sits: Sits,
    pub thread: Option<Thread>,
}

/// What an edge is, exactly. How far it runs follows from its points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Curve {
    Line,
    /// A full circle when the first point is also the last, else an arc.
    Circle { o: Vec3, axis: Vec3, r: f64 },
    /// `o + p cos t + q sin t`, with `p` and `q` at right angles.
    Ellipse { o: Vec3, p: Vec3, q: Vec3 },
    #[default]
    Other,
}

/// What happens to the surface at an edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bend {
    #[default]
    Sharp,
    /// One face runs into the other, as beside a round.
    Smooth,
    /// Only there because a face closes on itself. It is never drawn.
    Seam,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edge {
    pub id: u64,
    /// In order from one end to the other. They are corners of the triangles as well.
    pub pts: Vec<Vec3>,
    pub curve: Curve,
    /// The two faces beside it, by their place in the list. Twice the same at the rim of a sheet.
    pub faces: [usize; 2],
    pub bend: Bend,
}

/// A body in its place.
#[derive(Clone, Debug, Default)]
pub struct Body {
    pub id: u64,
    /// Bodies with the same number are copies of one part: they share a row of the parts list.
    pub part: u64,
    /// Bodies of one part with the same number here are one piece of it, such as the two halves of a bearing. Without one each counts by itself.
    pub piece: Option<u64>,
    /// In the parts list stands the name of the first body of a part.
    pub name: String,
    pub material: String,
    /// In grams, if it is known.
    pub mass: Option<f64>,
    /// How long it is cut from a bar, and its two ends in words. Where one has this, the parts list is a cut list.
    pub cut: Option<(f64, String)>,
    /// Corners of the triangles, what leads out of the material there, and the face each belongs to.
    pub at: Vec<Vec3>,
    pub out: Vec<Vec3>,
    pub face: Vec<u32>,
    /// Counter-clockwise seen from outside.
    pub tri: Vec<[u32; 3]>,
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
    /// Where it stands, if not where its points say.
    pub place: Option<Transform>,
    /// Stays whole when a section runs along it, as screws, pins and shafts do. Without a word it is judged by its shape: long, round and
    /// solid.
    pub whole: Option<bool>,
    /// How far it moves when everything is pulled apart, for views that show it so.
    pub apart: Option<Vec3>,
}

impl Curve {
    /// What a run of points is, for sources that do not know: a line, a circle, an arc, or something else.
    /// `tol` is how far a point may be off.
    pub fn of(pts: &[Vec3], tol: f64) -> Curve {
        let [a, .., b] = pts else { return Curve::Other };
        let (a, b) = (*a, *b);
        if pts.iter().any(|p| !p.is_finite()) { return Curve::Other; }
        if let Some(d) = (b - a).normalized() && pts.iter().all(|p| (*p - a).cross(d).norm() <= tol) && a.dist(b) > tol { return Curve::Line; }
        // three points far apart tell the circle
        let far = pts.iter().copied().max_by(|p, q| p.dist(a).total_cmp(&q.dist(a))).unwrap_or(a);
        let off = |p: &Vec3| (*p - a).cross((far - a).normalized().unwrap_or(Vec3::X)).norm();
        let Some(side) = pts.iter().copied().max_by(|p, q| off(p).total_cmp(&off(q))) else { return Curve::Other };
        let (u, v) = (far - a, side - a);
        let n = u.cross(v);
        if n.norm2() <= tol * tol * u.norm2() { return Curve::Other; }
        let o = a + (n.cross(u) * v.norm2() + v.cross(n) * u.norm2()) / (2.0 * n.norm2());
        let (Some(axis), r) = (n.normalized(), o.dist(a)) else { return Curve::Other };
        if r.is_finite() && pts.len() > 3 && pts.iter().all(|p| (p.dist(o) - r).abs() <= tol && (*p - o).dot(axis).abs() <= tol) { Curve::Circle { o, axis, r } } else { Curve::Other }
    }
}

impl Sits {
    /// How far a point is from the surface; below zero inside of a round shape or behind a plane.
    pub(crate) fn off(&self, p: Vec3) -> f64 {
        match *self {
            Sits::Plane { o, n } => (p - o).dot(n),
            Sits::Cylinder { o, axis, r } => (p - o).cross(axis).norm() - r,
            Sits::Cone { tip, axis, half } => { let y = p - tip; y.cross(axis).norm() * half.cos() - y.dot(axis) * half.sin() }
            Sits::Sphere { o, r } => p.dist(o) - r,
            Sits::Torus { o, axis, major, minor } => { let y = p - o; (y.cross(axis).norm() - major).hypot(y.dot(axis)) - minor }
            Sits::Other => 0.0,
        }
    }

    /// The direction in which [`Sits::off`] grows.
    pub(crate) fn away(&self, p: Vec3) -> Vec3 {
        let around = |o: Vec3, axis: Vec3| { let y = p - o; (y - axis * y.dot(axis)).normalized() };
        match *self {
            Sits::Plane { n, .. } => n,
            Sits::Cylinder { o, axis, .. } => around(o, axis).or_else(|| axis.any_perp()).unwrap_or(Vec3::X),
            Sits::Cone { tip, axis, half } => around(tip, axis).map_or(-axis, |e| e * half.cos() - axis * half.sin()),
            Sits::Sphere { o, .. } => (p - o).normalized().unwrap_or(Vec3::Z),
            Sits::Torus { o, axis, major, .. } => around(o, axis).and_then(|e| (p - o - e * major).normalized()).unwrap_or(axis),
            Sits::Other => Vec3::ZERO,
        }
    }

    /// Both are the same surface, to within `e`.
    pub(crate) fn same(&self, o: &Sits, e: f64) -> bool {
        let lined = |a: Vec3, d: Vec3, b: Vec3, f: Vec3| d.cross(f).norm() < 1e-7 && (b - a).cross(d).norm() < e;
        match (*self, *o) {
            (Sits::Plane { o: a, n }, Sits::Plane { o: b, n: m }) => n.cross(m).norm() < 1e-7 && (b - a).dot(n).abs() < e,
            (Sits::Cylinder { o: a, axis: d, r }, Sits::Cylinder { o: b, axis: f, r: s }) => (r - s).abs() < e && lined(a, d, b, f),
            (Sits::Cone { tip: a, axis: d, half: h }, Sits::Cone { tip: b, axis: f, half: g }) => a.dist(b) < e && d.dist(f) < 1e-7 && (h - g).abs() < 1e-7,
            (Sits::Sphere { o: a, r }, Sits::Sphere { o: b, r: s }) => a.dist(b) < e && (r - s).abs() < e,
            (Sits::Torus { o: a, axis: d, major: r, minor: t }, Sits::Torus { o: b, axis: f, major: s, minor: u }) => a.dist(b) < e && d.cross(f).norm() < 1e-7 && (r - s).abs() < e && (t - u).abs() < e,
            _ => false,
        }
    }


    /// How far a round shape reaches in a direction, where it does not go on for ever.
    pub(crate) fn reach(&self, d: Vec3) -> Option<f64> {
        match *self { Sits::Cylinder { o, axis, r } if axis.dot(d).abs() < 1e-6 => Some(o.dot(d) + r), Sits::Sphere { o, r } => Some(o.dot(d) + r), Sits::Torus { o, axis, major, minor } => Some(o.dot(d) + major * axis.cross(d).norm() + minor), _ => None }
    }
    pub(crate) fn is_plane(&self) -> bool { matches!(self, Sits::Plane { .. }) }
    pub(crate) fn known(&self) -> bool { !matches!(self, Sits::Other) }

    /// The smallest radius with which it bends. A plane does not.
    pub(crate) fn bow(&self) -> f64 {
        match *self { Sits::Cylinder { r, .. } | Sits::Sphere { r, .. } => r, Sits::Torus { minor, major, .. } => minor.min((major - minor).abs().max(minor * 0.1)), Sits::Plane { .. } | Sits::Cone { .. } | Sits::Other => f64::INFINITY }
    }

    /// The line everything turns about.
    pub(crate) fn axis(&self) -> Option<(Vec3, Vec3)> {
        match *self { Sits::Cylinder { o, axis, .. } | Sits::Torus { o, axis, .. } | Sits::Cone { tip: o, axis, .. } => Some((o, axis)), _ => None }
    }

    pub(crate) fn moved(&self, t: &Transform) -> Sits {
        match *self {
            Sits::Plane { o, n } => Sits::Plane { o: t.point(o), n: t.direction(n) },
            Sits::Cylinder { o, axis, r } => Sits::Cylinder { o: t.point(o), axis: t.direction(axis), r: r * t.scale() },
            Sits::Cone { tip, axis, half } => Sits::Cone { tip: t.point(tip), axis: t.direction(axis), half },
            Sits::Sphere { o, r } => Sits::Sphere { o: t.point(o), r: r * t.scale() },
            Sits::Torus { o, axis, major, minor } => Sits::Torus { o: t.point(o), axis: t.direction(axis), major: major * t.scale(), minor: minor * t.scale() },
            Sits::Other => Sits::Other,
        }
    }

    /// Nothing in it is infinite, directions have length one and radii are more than nothing. What is not sound counts as unknown.
    pub(crate) fn sound(self) -> Sits {
        let unit = |v: Vec3| if v.is_finite() { v.normalized() } else { None };
        let ok = |o: Vec3, r: f64| o.is_finite() && r.is_finite() && r > 0.0;
        match self {
            Sits::Plane { o, n } => match unit(n) { Some(n) if o.is_finite() => Sits::Plane { o, n }, _ => Sits::Other },
            Sits::Cylinder { o, axis, r } => match unit(axis) { Some(axis) if ok(o, r) => Sits::Cylinder { o, axis, r }, _ => Sits::Other },
            Sits::Cone { tip, axis, half } => match unit(axis) { Some(axis) if ok(tip, half) && half < 1.57 => Sits::Cone { tip, axis, half }, _ => Sits::Other },
            Sits::Sphere { o, r } if ok(o, r) => self,
            Sits::Torus { o, axis, major, minor } => match unit(axis) { Some(axis) if ok(o, major) && ok(o, minor) => Sits::Torus { o, axis, major, minor }, _ => Sits::Other },
            _ => Sits::Other,
        }
    }
}

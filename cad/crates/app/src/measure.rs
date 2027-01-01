//! What lies between two things: axes, flat faces, edges, or simply the nearest places.
use crate::about;
use crate::app::App;
use crate::kit::{fmt, wide};
use crate::tools::Slot;
use crate::work::{Picked, Sel, Work};
use app_ui::geom::Pt;
use kern_math::Vec3;
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;

#[derive(Clone, Copy, Debug)]
enum Thing { /** The middle line of something round. */ Axis { o: Vec3, d: Vec3 }, Flat { o: Vec3, n: Vec3 }, Line { o: Vec3, d: Vec3 }, Ball { o: Vec3 }, Other }

/// A result: what it is, how much, and between which two places.
#[derive(Clone, Debug)]
pub struct Reading { pub say: String, pub value: f64, pub unit: &'static str, pub a: Vec3, pub b: Vec3, /** More about it, each with its name. */ pub rows: Vec<(String, String)> }

fn thing(w: &Work, s: &Sel) -> Thing {
    match s {
        Sel::Face(f) => match w.find_face(f).map(|(b, i)| w.shown[b].seen.faces[i].sits) {
            Some(Sits::Plane { o, n }) => Thing::Flat { o, n }, Some(Sits::Cylinder { o, axis, .. }) => Thing::Axis { o, d: axis }, Some(Sits::Cone { tip, axis, .. }) => Thing::Axis { o: tip, d: axis }, Some(Sits::Torus { o, axis, .. }) => Thing::Axis { o, d: axis }, Some(Sits::Sphere { o, .. }) => Thing::Ball { o }, _ => Thing::Other,
        },
        Sel::Edge(e) => match about::edge_info(w, e) { Some(i) => match i.kind { EdgeKind::Circle { center, axis, .. } => Thing::Axis { o: center, d: axis }, EdgeKind::Line { dir } => Thing::Line { o: i.mid, d: dir }, _ => Thing::Other }, None => Thing::Other },
        _ => Thing::Other,
    }
}

/// Points and triangles of a face, or the pieces of an edge.
struct Skin { tri: Vec<[Vec3; 3]>, line: Vec<[Vec3; 2]> }
fn skin(w: &Work, s: &Sel) -> Option<Skin> {
    match s {
        Sel::Face(f) => { let (b, i) = w.find_face(f)?; let m = &w.shown[b].seen.mesh; Some(Skin { tri: m.triangles_of(i as u32).collect(), line: vec![] }) }
        Sel::Edge(e) => {
            let (b, i) = w.find_edge(e)?;
            let p = &w.shown[b].seen.mesh.edges.get(i)?.pts;
            // long straight pieces are divided, so that the middle of one can be the nearest
            Some(Skin { tri: vec![], line: p.windows(2).flat_map(|q| { let n = (q[0].dist(q[1]) / 0.5).ceil().clamp(1.0, 200.0) as usize; let (a, b) = (q[0], q[1]); (0..n).map(move |k| [a.lerp(b, k as f64 / n as f64), a.lerp(b, (k + 1) as f64 / n as f64)]) }).collect() })
        }
        _ => None,
    }
}
fn on_line(p: Vec3, a: Vec3, b: Vec3) -> Vec3 { let d = b - a; a + d * ((p - a).dot(d) / d.norm2().max(1e-18)).clamp(0.0, 1.0) }
fn on_triangle(p: Vec3, t: &[Vec3; 3]) -> Vec3 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let n = (b - a).cross(c - a);
    let k = n.norm2();
    if k > 1e-24 {
        let q = p - n * ((p - a).dot(n) / k);
        if (b - a).cross(q - a).dot(n) >= 0.0 && (c - b).cross(q - b).dot(n) >= 0.0 && (a - c).cross(q - c).dot(n) >= 0.0 { return q; }
    }
    [on_line(p, a, b), on_line(p, b, c), on_line(p, c, a)].into_iter().min_by(|x, y| x.dist(p).total_cmp(&y.dist(p))).unwrap_or(a)
}
impl Skin {
    fn near(&self, p: Vec3) -> Option<Vec3> { self.tri.iter().map(|t| on_triangle(p, t)).chain(self.line.iter().map(|l| on_line(p, l[0], l[1]))).min_by(|a, b| a.dist(p).total_cmp(&b.dist(p))) }
    /// Some of its points, spread over all of it.
    fn some(&self, most: usize) -> Vec<Vec3> { let n = self.tri.len() + self.line.len(); let step = n.div_ceil(most).max(1); self.tri.iter().map(|t| (t[0] + t[1] + t[2]) / 3.0).chain(self.line.iter().map(|l| l[0])).step_by(step).collect() }
}
/// The two places that are nearest to each other.
fn nearest(a: &Skin, b: &Skin) -> Option<(Vec3, Vec3)> {
    let mut best: Option<(Vec3, Vec3)> = None;
    for p in a.some(60) {
        let mut p = p;
        let mut q = b.near(p)?;
        for _ in 0..24 { let r = a.near(q)?; if r.dist(p) < 1e-9 { break; } p = r; q = b.near(p)?; }
        if best.is_none_or(|o| p.dist(q) < o.0.dist(o.1) - 1e-12) { best = Some((p, q)); }
    }
    best
}

/// Nearest places of two straight lines without ends, and whether they run side by side.
fn lines(o: Vec3, d: Vec3, q: Vec3, e: Vec3, like: Vec3) -> (Vec3, Vec3, bool) {
    if d.cross(e).norm() < 1e-7 { let a = o + d * (like - o).dot(d); return (a, q + e * (a - q).dot(e), true); }
    let (w, b) = (o - q, d.dot(e));
    let k = 1.0 - b * b;
    let (x, y) = (w.dot(d), w.dot(e));
    (o + d * ((b * y - x) / k), q + e * ((y - b * x) / k), false)
}

/// Between two things, and how they join where they are edges of surfaces.
pub fn between(w: &Work, x: &Picked, y: &Picked) -> Option<Reading> {
    let mut r = distance(w, x, y)?;
    if matches!((&x.what, &y.what), (Sel::Edge(_), Sel::Edge(_))) { r.rows.extend(joined(w, &[&x.what, &y.what])); }
    Some(r)
}
fn distance(w: &Work, x: &Picked, y: &Picked) -> Option<Reading> {
    let (p, q) = (thing(w, &x.what), thing(w, &y.what));
    let at = |s: &Picked| s.at.unwrap_or(Vec3::ZERO);
    let angle = |a: Vec3, b: Vec3| { let t = a.cross(b).norm().atan2(a.dot(b)).to_degrees(); if t > 90.0 { 180.0 - t } else { t } };
    let made = |say: &str, a: Vec3, b: Vec3, rows: Vec<(String, String)>| {
        let d = b - a;
        let mut rows = rows;
        rows.extend([("Along X", d.x), ("Along Y", d.y), ("Along Z", d.z)].map(|(n, v)| (n.to_string(), format!("{} mm", fmt(v.abs(), 3)))));
        Some(Reading { say: say.into(), value: d.norm(), unit: "mm", a, b, rows })
    };
    let close = || nearest(&skin(w, &x.what)?, &skin(w, &y.what)?);
    // the nearest places are worth knowing where the main answer is another one
    let gap = || close().map(|(a, b)| vec![("Nearest places".to_string(), format!("{} mm", fmt(a.dist(b), 2)))]).unwrap_or_default();
    match (p, q) {
        (Thing::Axis { o, d }, Thing::Axis { o: r, d: e }) => {
            let (a, b, side) = lines(o, d, r, e, at(x));
            if side && a.dist(b) < 1e-6 { let mut l = made("On the same axis", a, b, vec![])?; l.rows = gap(); return Some(l); }
            let mut rows = gap();
            if !side { rows.insert(0, ("Angle".into(), format!("{}°", fmt(angle(d, e), 2)))); }
            made("Between the axes", a, b, rows)
        }
        (Thing::Flat { o, n }, Thing::Flat { o: r, n: m }) => {
            if n.cross(m).norm() < 1e-7 { let a = at(x) - n * (at(x) - o).dot(n); return made("Between the faces", a, a + n * (r - a).dot(n), vec![]); }
            let (a, b) = close()?;
            let mut l = made("Angle", a, b, vec![])?;
            (l.value, l.unit) = (angle(n, m), "°");
            l.rows = vec![("Nearest places".into(), format!("{} mm", fmt(a.dist(b), 2)))];
            Some(l)
        }
        (Thing::Flat { o, n }, Thing::Axis { o: r, d } | Thing::Line { o: r, d }) | (Thing::Axis { o: r, d } | Thing::Line { o: r, d }, Thing::Flat { o, n }) if n.dot(d).abs() < 1e-7 => {
            let first = matches!(p, Thing::Flat { .. });
            let b = r + d * ((if first { at(y) } else { at(x) }) - r).dot(d);
            let a = b - n * (b - o).dot(n);
            let say = if matches!(p, Thing::Axis { .. }) || matches!(q, Thing::Axis { .. }) { "From the axis to the face" } else { "From the edge to the face" };
            if first { made(say, a, b, vec![]) } else { made(say, b, a, vec![]) }
        }
        (Thing::Line { o, d }, Thing::Line { o: r, d: e }) if d.cross(e).norm() < 1e-7 => { let (a, b, _) = lines(o, d, r, e, at(x)); made("Between the edges", a, b, vec![]) }
        (Thing::Ball { o }, Thing::Ball { o: r }) => made("Between the middles", o, r, gap()),
        _ => {
            let (a, b) = close()?;
            let turn = match (p, q) { (Thing::Line { d, .. }, Thing::Line { d: e, .. }) => Some(angle(d, e)), (Thing::Line { d, .. } | Thing::Axis { d, .. }, Thing::Flat { n, .. }) | (Thing::Flat { n, .. }, Thing::Line { d, .. } | Thing::Axis { d, .. }) => Some(90.0 - angle(d, n)), _ => None };
            made("Nearest places", a, b, turn.map(|t| vec![("Angle".to_string(), format!("{}°", fmt(t, 2)))]).unwrap_or_default())
        }
    }
}

/// How two faces join along an edge, or two surfaces along theirs.
fn joined(w: &Work, l: &[&Sel]) -> Vec<(String, String)> {
    let Some(s) = w.seam_at(l) else { return vec![] };
    let k = crate::joins::kind(&s);
    let mut v = vec![("Join".to_string(), k.name().to_string())];
    let angle = s.angle.to_degrees();
    if s.gap > 1e-5 || k == crate::joins::Kind::Open { v.push(("Gap".into(), format!("{} mm", crate::view::checks::tiny(s.gap, "")))); }
    v.push(("Angle".into(), crate::view::checks::tiny(angle, "°")));
    // at a corner nobody asks for the rest
    if angle < crate::joins::CORNER { v.push(("Curvature jump".into(), crate::view::checks::tiny(s.jump * 100.0, " %"))); }
    v
}

/// What is worth knowing about one thing.
pub fn alone(w: &Work, s: &Sel) -> Vec<(String, String)> {
    let mm = |v: f64| format!("{} mm", fmt(v, 3));
    match s {
        Sel::Edge(e) => { let Some(i) = about::edge_info(w, e) else { return vec![] }; let join = joined(w, &[s]); let mut v = vec![("Length".into(), mm(i.len))]; if let EdgeKind::Circle { center, r, .. } = i.kind { v.push(("Diameter".into(), format!("⌀{}", fmt(2.0 * r, 3)))); v.push(("Middle".into(), [center.x, center.y, center.z].map(|c| fmt(c, 2)).join(", "))); } v.extend(join); v }
        Sel::Face(f) => {
            let Some((b, i)) = w.find_face(f) else { return vec![] };
            let mut v = vec![];
            if let Some(a) = w.shown[b].solid.body.faces().ok().and_then(|l| l.get(i).map(|q| q.area)) { v.push(("Area".into(), format!("{} mm²", wide(a)))); }
            match w.shown[b].seen.faces[i].sits { Sits::Cylinder { r, .. } => v.push(("Diameter".into(), format!("⌀{}", fmt(2.0 * r, 3)))), Sits::Sphere { r, .. } => v.push(("Diameter".into(), format!("⌀{}", fmt(2.0 * r, 3)))), Sits::Cone { half, .. } => v.push(("Opens by".into(), format!("{}°", fmt(2.0 * half.to_degrees(), 2)))), Sits::Torus { minor, .. } => v.push(("Radius".into(), format!("R{}", fmt(minor, 3)))), Sits::Plane { n, .. } if n.z.abs() > 1.0 - 1e-9 => v.push(("Height above the bottom".into(), mm(w.shown[b].seen.faces[i].spot.z - w.bounds().min.z))), _ => {} }
            v
        }
        _ => vec![],
    }
}

impl App {
    pub fn measure_click(&mut self, p: Pt) {
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        let Some(u) = w.under(p, true, true) else { return };
        let Some(tool) = &mut w.tool else { return };
        if tool.ends.len() > 1 { tool.ends.clear(); }
        tool.ends.push(Picked { what: u.what, at: Some(u.at) });
        tool.slot = (tool.ends.len() == 1).then_some(Slot::Second);
        w.paint(t, false);
    }
    pub fn measure_again(&mut self) { let t = self.t; if let Some(w) = self.work_mut() { if let Some(x) = &mut w.tool { x.ends.clear(); x.slot = None; } w.paint(t, false); } }
    /// Between the two picked things, or from the first to what the pointer is over.
    pub fn reading(&self) -> Option<Reading> {
        let w = self.work()?;
        let t = w.tool.as_ref().filter(|t| t.id == "measure")?;
        let a = t.ends.first()?;
        if let Some(b) = t.ends.get(1) { return between(w, a, b); }
        let h = w.hot.as_ref()?;
        if w.same(&a.what, &h.what) { return None; }
        between(w, a, &Picked { what: h.what.clone(), at: Some(h.at) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_and_their_nearest_places() {
        let (a, b, side) = lines(Vec3::ZERO, Vec3::X, Vec3::new(5.0, 3.0, 2.0), Vec3::Y, Vec3::ZERO);
        assert!(!side && a.dist(Vec3::new(5.0, 0.0, 0.0)) < 1e-12 && b.dist(Vec3::new(5.0, 0.0, 2.0)) < 1e-12);
        let (a, b, side) = lines(Vec3::ZERO, Vec3::Z, Vec3::new(3.0, 4.0, 9.0), -Vec3::Z, Vec3::new(1.0, 1.0, 7.0));
        assert!(side && (a.dist(b) - 5.0).abs() < 1e-12 && a.z == 7.0);
    }
    #[test]
    fn nearest_places_of_two_shapes() {
        let tri = |z: f64| Skin { tri: vec![[Vec3::new(0.0, 0.0, z), Vec3::new(10.0, 0.0, z), Vec3::new(0.0, 10.0, z)]], line: vec![] };
        let (a, b) = nearest(&tri(0.0), &tri(4.0)).unwrap();
        assert!((a.dist(b) - 4.0).abs() < 1e-9);
        // two edges that pass each other
        let e = |a: Vec3, b: Vec3| Skin { tri: vec![], line: (0..40).map(|i| [a.lerp(b, i as f64 / 40.0), a.lerp(b, (i + 1) as f64 / 40.0)]).collect() };
        let (a, b) = nearest(&e(Vec3::new(-10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)), &e(Vec3::new(3.0, -8.0, 6.0), Vec3::new(3.0, 9.0, 6.0))).unwrap();
        assert!((a.dist(b) - 6.0).abs() < 1e-9 && (a.x - 3.0).abs() < 1e-6);
    }
}

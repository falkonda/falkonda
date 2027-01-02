//! What lies between two things: axes, flat faces, edges, or simply the nearest places. The sums are in `app_stage::gauge`.
use ecad_say::{Said, say};
use crate::about;
use crate::app::App;
use crate::kit::{fmt, wide};
use crate::tools::Slot;
use crate::work::{Picked, Sel, Work};
use app_stage::gauge::{self, Hull, Thing};
use app_ui::geom::Pt;
use kern_math::Vec3;
use kern_occt::show::Sits;
use kern_script::kernel::EdgeKind;

/// A result: what it is, how much, and between which two places.
#[derive(Clone, Debug)]
pub struct Reading { pub say: Said, pub value: f64, pub unit: &'static str, pub a: Vec3, pub b: Vec3, /** More about it, each with its name. */ pub rows: Vec<(Said, Said)> }

fn thing(w: &Work, s: &Sel) -> Thing {
    match s {
        Sel::Face(f) => match w.find_face(f).map(|(b, i)| w.shown[b].seen.faces[i].sits) {
            Some(Sits::Plane { o, n }) => Thing::Flat { o, n }, Some(Sits::Cylinder { o, axis, .. }) => Thing::Axis { o, d: axis }, Some(Sits::Cone { tip, axis, .. }) => Thing::Axis { o: tip, d: axis }, Some(Sits::Torus { o, axis, .. }) => Thing::Axis { o, d: axis }, Some(Sits::Sphere { o, .. }) => Thing::Ball { o }, _ => Thing::Other,
        },
        Sel::Edge(e) => match about::edge_info(w, e) { Some(i) => match i.kind { EdgeKind::Circle { center, axis, .. } => Thing::Axis { o: center, d: axis }, EdgeKind::Line { dir } => Thing::Line { o: i.mid, d: dir }, _ => Thing::Other }, None => Thing::Other },
        _ => Thing::Other,
    }
}
fn hull(w: &Work, s: &Sel) -> Option<Hull> {
    match s {
        Sel::Face(f) => { let (b, i) = w.find_face(f)?; Some(Hull::face(w.shown[b].seen.mesh.triangles_of(i as u32).collect())) }
        Sel::Edge(e) => { let (b, i) = w.find_edge(e)?; Some(Hull::edge(&w.shown[b].seen.mesh.edges.get(i)?.pts)) }
        _ => None,
    }
}
/// Between two things, and how they join where they are edges of surfaces.
pub fn between(w: &Work, x: &Picked, y: &Picked) -> Option<Reading> {
    let mut r = distance(w, x, y)?;
    if matches!((&x.what, &y.what), (Sel::Edge(_), Sel::Edge(_))) { r.rows.extend(joined(w, &[&x.what, &y.what])); }
    Some(r)
}
fn distance(w: &Work, x: &Picked, y: &Picked) -> Option<Reading> {
    let at = |s: &Picked| s.at.unwrap_or(Vec3::ZERO);
    let r = gauge::between(thing(w, &x.what), thing(w, &y.what), [at(x), at(y)], || gauge::nearest(&hull(w, &x.what)?, &hull(w, &y.what)?))?;
    let rows = r.rows.iter().map(|q| (Said::known(q.name), Said::measure(format!("{}{}", fmt(q.value, q.digits), if q.degrees { "°" } else { " mm" })))).collect();
    Some(Reading { say: Said::known(r.say), value: r.value, unit: if r.degrees { "°" } else { "mm" }, a: r.a, b: r.b, rows })
}

/// How two faces join along an edge, or two surfaces along theirs.
fn joined(w: &Work, l: &[&Sel]) -> Vec<(Said, Said)> {
    let Some(s) = w.seam_at(l) else { return vec![] };
    let k = crate::joins::kind(&s);
    let mut v = vec![(say!("Join"), Said::from(k.name()))];
    let angle = s.angle.to_degrees();
    if s.gap > 1e-5 || k == crate::joins::Kind::Open { v.push((say!("Gap"), crate::view::checks::tiny(s.gap, " mm"))); }
    v.push((say!("Angle"), crate::view::checks::tiny(angle, "°")));
    // at a corner nobody asks for the rest
    if angle < crate::joins::CORNER { v.push((say!("Curvature jump"), crate::view::checks::tiny(s.jump * 100.0, " %"))); }
    v
}

/// What is worth knowing about one thing.
pub fn alone(w: &Work, s: &Sel) -> Vec<(Said, Said)> {
    let mm = |v: f64| say!("{} mm", fmt(v, 3));
    match s {
        Sel::Edge(e) => { let Some(i) = about::edge_info(w, e) else { return vec![] }; let join = joined(w, &[s]); let mut v = vec![(say!("Length"), mm(i.len))]; if let EdgeKind::Circle { center, r, .. } = i.kind { v.push((say!("Diameter"), say!("⌀{}", fmt(2.0 * r, 3)))); v.push((say!("Middle"), Said::from([center.x, center.y, center.z].map(|c| fmt(c, 2)).join(", ")))); } v.extend(join); v }
        Sel::Face(f) => {
            let Some((b, i)) = w.find_face(f) else { return vec![] };
            let mut v = vec![];
            if let Some(a) = w.shown[b].solid.body.faces().ok().and_then(|l| l.get(i).map(|q| q.area)) { v.push((say!("Area"), say!("{} mm²", wide(a)))); }
            match w.shown[b].seen.faces[i].sits { Sits::Cylinder { r, .. } => v.push((say!("Diameter"), say!("⌀{}", fmt(2.0 * r, 3)))), Sits::Sphere { r, .. } => v.push((say!("Diameter"), say!("⌀{}", fmt(2.0 * r, 3)))), Sits::Cone { half, .. } => v.push((say!("Opens by"), say!("{}°", fmt(2.0 * half.to_degrees(), 2)))), Sits::Torus { minor, .. } => v.push((say!("Radius"), say!("R{}", fmt(minor, 3)))), Sits::Plane { n, .. } if n.z.abs() > 1.0 - 1e-9 => v.push((say!("Height above the bottom"), mm(w.shown[b].seen.faces[i].spot.z - w.bounds().min.z))), _ => {} }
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

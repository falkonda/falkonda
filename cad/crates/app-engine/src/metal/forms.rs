//! What a punch pressed into a sheet: louvres, bridges, raised fields, collars. The sheet is stretched there and not bent, so such a form keeps
//! its outline in the flat sheet and is not laid flat. What it is called follows from how it looks, so parts of other programs are read too.
use super::*;
use app_doc::metal::Press;
use kern_occt::show::{Fine, Lie, show};
use kern_script::kernel::EdgeInfo;

/// A form pressed into the flat sheet.
#[derive(Clone, Debug)]
pub struct Formed {
    pub press: Press,
    /// Its border in the flat sheet, anticlockwise.
    pub ring: Vec<Bit>,
    /// Towards who looks at the flat sheet, and how far it stands out of the sheet there.
    pub up: bool, pub tall: f64,
    /// The hole that is cut before a collar is pulled: where, and its diameter.
    pub pilot: Option<(Point2, f64)>,
    /// The flat piece it is pressed into.
    pub zone: usize,
    /// Its faces in the body.
    pub faces: Vec<usize>,
    /// How it looks: places in the flat sheet with the height above the skin, the way out of the metal there, and triangles.
    pub skin: Vec<(Point2, f64, Vec3)>, pub tri: Vec<[u32; 3]>,
}
impl Formed {
    /// The layer it stands on in a file for a machine.
    pub fn layer(&self) -> &'static str { layer(&self.press, self.up) }
    pub fn mid(&self) -> Point2 { let p = points(&self.ring, 0.1); let (lo, hi) = p.iter().fold((p[0], p[0]), |a, q| (a.0.min(*q), a.1.max(*q))); (lo + hi) * 0.5 }
    /// How long and how wide its border is.
    pub fn size(&self) -> Vec2 { let p = points(&self.ring, 0.1); let (lo, hi) = p.iter().fold((p[0], p[0]), |a, q| (a.0.min(*q), a.1.max(*q))); hi - lo }
}
/// Every kind has a layer of its own, one for each side of the sheet.
pub fn layer(p: &Press, up: bool) -> &'static str {
    match (p, up) {
        (Press::Louver, true) => "LOUVER_UP", (Press::Louver, _) => "LOUVER_DOWN", (Press::Bridge, true) => "BRIDGE_UP", (Press::Bridge, _) => "BRIDGE_DOWN",
        (Press::Emboss, true) => "EMBOSS_UP", (Press::Emboss, _) => "EMBOSS_DOWN", (Press::Bead, true) => "BEAD_UP", (Press::Bead, _) => "BEAD_DOWN",
        (Press::Dimple, true) => "DIMPLE_UP", (Press::Dimple, _) => "DIMPLE_DOWN", (Press::Collar, true) => "EXTRUDED_HOLE_UP", (Press::Collar, _) => "EXTRUDED_HOLE_DOWN",
    }
}

/// A body as it is gone through: its faces and edges, and which edges every face has.
pub(super) struct See<'a> { pub b: &'a Body, pub all: &'a [Lie], pub edges: &'a [EdgeInfo], pub of: Vec<Vec<usize>>, pub t: f64 }
impl See<'_> {
    pub fn other(&self, e: usize, f: usize) -> usize { let p = self.edges[e].faces; p[usize::from(p[0] == f)] }
    fn plane(&self, f: usize) -> Option<(Vec3, Vec3)> { if let Sits::Plane { o, n } = self.all[f].sits { Some((o, n)) } else { None } }
    /// The edges around a face, one list for every border of it.
    fn wires(&self, f: usize) -> Vec<Vec<usize>> {
        let mut out: Vec<(usize, Vec<usize>)> = vec![];
        for e in &self.of[f] { for s in self.b.parts.edges[*e].sides.iter().filter(|s| s.face == f) { match out.iter_mut().find(|w| w.0 == s.wire) { Some(w) => w.1.push(*e), None => out.push((s.wire, vec![*e])) } } }
        out.into_iter().map(|w| w.1).collect()
    }
    fn reach(&self, w: &[usize], n: Vec3) -> (Vec3, f64) {
        let p: Vec<Vec3> = w.iter().flat_map(|e| trace(self.b, *e)).collect();
        let c = p.iter().fold(Vec3::ZERO, |a, v| a + *v) / p.len().max(1) as f64;
        let c = c - n * c.dot(n);
        (c, p.iter().map(|v| (*v - n * v.dot(n)).dist(c)).fold(0.0, f64::max))
    }
    /// The borders of openings in a face: all but the one that reaches farthest.
    fn openings(&self, f: usize, n: Vec3) -> Vec<Vec<usize>> {
        let mut w = self.wires(f);
        if w.len() < 2 { return vec![]; }
        let far = w.iter().enumerate().map(|(i, r)| (i, self.reach(r, n).1)).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |q| q.0);
        w.remove(far);
        w
    }
    /// Everything that hangs on these edges without the two skins of the sheet.
    fn hangs(&self, ring: &[usize], skin: &dyn Fn(usize) -> bool) -> Vec<usize> {
        let mut out: Vec<usize> = vec![];
        let mut todo: Vec<usize> = ring.iter().flat_map(|e| self.edges[*e].faces).filter(|f| !skin(*f)).collect();
        while let Some(f) = todo.pop() {
            if out.contains(&f) { continue; }
            out.push(f);
            todo.extend(self.of[f].iter().map(|e| self.other(*e, f)).filter(|g| !skin(*g)));
        }
        out
    }
    /// Whether a bend leads from here into what hangs in an opening: then it is a tab, which is laid flat like everything else.
    fn tab(&self, ring: &[usize], skin: &dyn Fn(usize) -> bool, creases: &dyn Fn(usize) -> bool) -> bool {
        ring.iter().any(|&e| {
            if creases(e) { return true; }
            let EdgeKind::Line { dir } = self.edges[e].kind else { return false };
            if self.edges[e].bend != Joint::Smooth { return false; }
            let Some(&first) = self.edges[e].faces.iter().find(|f| !skin(**f)) else { return false };
            let (at, mut seen, mut todo) = (self.edges[e].mid, vec![first], vec![first]);
            while let Some(f) = todo.pop() {
                if !matches!(self.all[f].sits, Sits::Plane { .. } | Sits::Cylinder { .. }) { return false; }
                for &k in &self.of[f] {
                    if self.edges[k].bend != Joint::Smooth { continue; }
                    let g = self.other(k, f);
                    let EdgeKind::Line { dir: d } = self.edges[k].kind else { if skin(g) || !matches!(self.all[g].sits, Sits::Plane { .. }) { return false; } else { continue } };
                    // back in the sheet at another place: it is held on two sides
                    if skin(g) { if d.cross(dir).norm() > 1e-6 || (self.edges[k].mid - at).cross(dir).norm() > 1e-5 { return false; } continue; }
                    if !seen.contains(&g) { seen.push(g); todo.push(g); }
                }
            }
            true
        })
    }
}

/// Something that stands out of a flat face: the edges around it there, its faces, and what it is.
pub(super) struct Raised { pub ring: Vec<usize>, pub faces: Vec<usize>, /** The edges around it on the other side of the sheet. */ pub back: Vec<usize>, /** `None` for something that is no sheet, as a nut that was pressed in. */ pub press: Option<Press>, /** Its border here is that of a hole. */ pub hole: bool, pub up: bool, pub tall: f64 }

/// What stands out of a flat face of a sheet.
pub(super) fn raised(s: &See, f: usize, creases: &dyn Fn(usize) -> bool) -> Vec<Raised> {
    let Some((o, n)) = s.plane(f) else { return vec![] };
    let on = |g: usize, h: f64, k: f64| s.plane(g).is_some_and(|(p, m)| m.dot(n) * k > 1.0 - 1e-9 && ((p - o).dot(n) - h).abs() < 1e-5);
    let skin = |g: usize| on(g, 0.0, 1.0) || on(g, -s.t, -1.0);
    let mut out = vec![];
    for ring in s.openings(f, n) {
        let mut faces = s.hangs(&ring, &skin);
        if faces.is_empty() { continue; }
        let high = |l: &[usize]| l.iter().flat_map(|g| &s.of[*g]).flat_map(|e| trace(s.b, *e)).map(|p| (p - o).dot(n)).fold((0.0f64, -s.t), |a, h| (a.0.max(h), a.1.min(h)));
        let under = |g: usize| on(g, -s.t, -1.0);
        let edge_of = |l: &[usize]| -> Vec<usize> { let mut v: Vec<usize> = l.iter().flat_map(|g| s.of[*g].iter().copied().filter(|e| under(s.other(*e, *g)))).collect(); v.sort_unstable(); v.dedup(); v };
        let mut back = edge_of(&faces);
        let through = !back.is_empty();
        if !through {
            // a form that is closed has its other side for itself
            let (c, r) = s.reach(&ring, n);
            let other = (0..s.all.len()).filter(|g| under(*g)).flat_map(|g| s.openings(g, n)).find(|w| { let (d, q) = s.reach(w, n); d.dist(c) < 0.5 * r.min(q) + 1e-6 });
            if let Some(w) = other { faces.extend(s.hangs(&w, &skin)); faces.sort_unstable(); faces.dedup(); back = w; }
        }
        let (hi, lo) = high(&faces);
        if hi < 1e-4 && lo > -s.t - 1e-4 || s.tab(&ring, &skin, creases) || s.tab(&back, &skin, creases) { continue; }
        let up = hi > -s.t - lo;
        let tall = if up { hi } else { -s.t - lo };
        let beside = |e: &usize| s.edges[*e].faces.into_iter().find(|g| !skin(*g));
        // straight up beside a flat face: something that stands on the sheet
        let wall = |w: &[usize], k: Joint| !w.is_empty() && w.iter().all(|e| s.edges[*e].bend == k && beside(e).is_some_and(|g| match s.all[g].sits { Sits::Plane { n: m, .. } => m.dot(n).abs() < 1e-6, Sits::Cylinder { axis, .. } => axis.cross(n).norm() < 1e-6, _ => false }));
        let stud = back.is_empty() || through && (wall(&ring, Joint::Concave) && wall(&back, Joint::Convex) || wall(&ring, Joint::Convex) && wall(&back, Joint::Concave));
        let round = { let c: Vec<(Vec3, f64)> = ring.iter().filter_map(|e| if let EdgeKind::Circle { center, r, .. } = s.edges[*e].kind { Some((center, r)) } else { None }).collect(); c.len() == ring.len() && c.iter().all(|q| q.0.dist(c[0].0) < 1e-5 && (q.1 - c[0].1).abs() < 1e-5) };
        let flat_top = faces.iter().any(|g| s.plane(*g).is_some_and(|(p, m)| m.cross(n).norm() < 1e-6 && ((p - o).dot(n) - if up { hi } else { lo }).abs() < 1e-4));
        let sharp: Vec<(Vec3, Vec3)> = ring.iter().filter(|e| s.edges[**e].bend != Joint::Smooth).filter_map(|e| if let EdgeKind::Line { dir } = s.edges[*e].kind { Some((s.edges[*e].mid, dir)) } else { None }).collect();
        let lines = sharp.iter().enumerate().filter(|(i, a)| !sharp[..*i].iter().any(|b| a.1.cross(b.1).norm() < 1e-6 && (a.0 - b.0).cross(a.1).norm() < 1e-5)).count();
        let press = if stud { None } else if !through { Some(if round || flat_top { Press::Emboss } else { Press::Bead }) }
            else if round || lines == 0 { Some(if faces.iter().any(|g| matches!(s.all[*g].sits, Sits::Cone { .. })) { Press::Dimple } else { Press::Collar }) }
            else { Some(if lines > 1 { Press::Bridge } else { Press::Louver }) };
        out.push(Raised { hole: stud && wall(&ring, Joint::Convex), ring, faces, back, press, up, tall });
    }
    out
}
/// How much metal is in a form, in square millimetres of the flat sheet, how long its wall is from its border to its hole if it is round, and
/// its skin as triangles in space.
#[expect(clippy::type_complexity)]
pub(super) fn metal_in(s: &See, r: &Raised, o: Vec3, n: Vec3, mid: Option<Vec3>) -> Option<([f64; 2], Vec<(Vec3, Vec3)>, Vec<[u32; 3]>)> {
    let size = r.ring.iter().map(|e| s.edges[*e].len).sum::<f64>();
    let m = show(s.b, Fine { chord: (1e-4 * size).clamp(5e-4, 0.01), turn: 0.15, small: 0.0 }).ok()?;
    let mut name = vec![u32::MAX; m.at.len()];
    let (mut v, mut tri, mut sum, mut long) = (vec![], vec![], 0.0, 0.0);
    for q in &m.tri {
        if !r.faces.contains(&(m.face[q[0] as usize] as usize)) { continue; }
        let p = q.map(|i| m.at[i as usize]);
        let h = p.iter().map(|v| (*v - o).dot(n)).sum::<f64>() / 3.0;
        let part = h * 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).dot(n);
        sum += part;
        if let Some(c) = mid { let d = (p[0] + p[1] + p[2]) / 3.0 - c; long += part / (TAU * (d - n * d.dot(n)).norm().max(1e-6)); }
        tri.push(q.map(|i| { let k = &mut name[i as usize]; if *k == u32::MAX { *k = v.len() as u32; v.push((m.at[i as usize], m.out[i as usize])); } *k }));
    }
    Some(([sum / s.t, long / s.t], v, tri))
}

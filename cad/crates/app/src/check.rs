//! What is looked at next to the window after every build: whether the skin is closed, and where the material is thinnest.
use crate::app::App;
use crate::export::{closed, join};
use crate::work::Checks;
use app_doc::names::Face;
use app_doc::steps::Does;
use app_stage::Ray;
use app_stage::mesh::Mesh;
use kern_math::Vec3;
use rayon::prelude::*;
use std::collections::HashSet;
use std::sync::Arc;

/// A body: its triangles, the names of its faces, and which of them only round or break an edge.
pub struct Skin { pub mesh: Arc<Mesh>, pub names: Arc<Vec<Face>>, pub trim: Vec<bool> }

/// Rays from this far inside, so that they do not meet the face they start on.
const IN: f64 = 0.02;

/// The shortest way straight through the material, the face it was measured from, and where.
pub fn thinnest(m: &Mesh, trim: &[bool]) -> Option<(f64, usize, Vec3)> {
    let mut of: Vec<Vec<(usize, f64)>> = vec![vec![]; m.faces];
    let part = |t: usize| { let [a, b, c] = m.tri[t].map(|i| m.at(i)); (a, b - a, c - a) };
    for t in 0..m.tri.len() { let (_, u, v) = part(t); let area = u.cross(v).norm() / 2.0; if area > 0.0 && let Some(l) = of.get_mut(m.face_of(t) as usize) { l.push((t, area)); } }
    let mut best: Option<(f64, usize, Vec3)> = None;
    for (f, list) in of.iter().enumerate() {
        if trim.get(f) == Some(&true) { continue; }
        let whole: f64 = list.iter().map(|t| t.1).sum();
        // as many places as the face is large, spread evenly over it
        let n = (whole / 40.0).ceil().clamp(6.0, 48.0) as usize;
        let (mut i, mut sum) = (0, 0.0);
        for k in 0..n {
            let at = whole * (k as f64 + 0.5) / n as f64;
            while i + 1 < list.len() && sum + list[i].1 < at { sum += list[i].1; i += 1; }
            let Some((t, area)) = list.get(i) else { break };
            let (p, u, v) = part(*t);
            // somewhere in the triangle, never on its rim
            let (mut x, mut y) = (0.12 + 0.76 * ((at - sum) / area).clamp(0.0, 1.0), 0.12 + 0.76 * ((k as f64 + 0.5) * 0.618_034).fract());
            if x + y > 0.94 { (x, y) = ((1.0 - x) * 0.9, (1.0 - y) * 0.9); }
            let Some(out) = u.cross(v).normalized() else { continue };
            let from = p + u * x + v * y;
            let Some(h) = m.ray(Ray { o: from - out * IN, d: -out }, None) else { continue };
            let wall = h.t + IN;
            // the way out has to be a wall as well: not a rounded edge, and not a side that leans far over
            if wall < 0.05 || trim.get(h.face as usize) == Some(&true) || h.normal.dot(out).abs() < 0.86 { continue; }
            if best.is_none_or(|b| wall < b.0 - 1e-6) { best = Some((wall, f, from)); }
        }
    }
    best
}

fn tight(m: &Mesh) -> bool { let at: Vec<Vec3> = (0..m.v.len() as u32).map(|i| m.at(i)).collect(); closed(&join(&at, &m.tri).1) }

impl App {
    /// Looks at the open part, if nothing changes in the meantime.
    pub fn look_over(&mut self, id: u32) {
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        if w.pale || w.shown.is_empty() { w.checks = None; return; }
        let no = w.no;
        let trims: HashSet<u32> = w.part.steps.iter().filter(|s| matches!(s.does, Does::Round(_) | Does::Chamfer(_))).map(|s| s.id).collect();
        // a surface is open on purpose and has no wall; what is right for one screw is right for all that are like it
        let mut had = HashSet::new();
        let all: Vec<(Arc<Mesh>, Arc<Vec<Face>>)> = w.shown.iter().filter(|s| !s.solid.body.sheet && had.insert(s.seen.mesh.kin.0)).map(|s| (s.seen.mesh.clone(), s.solid.faces.clone())).collect();
        if all.is_empty() { w.checks = Some(Checks { closed: None, thin: None }); return; }
        self.worker.later(move |_| {
            let skins: Vec<Skin> = all.into_iter().map(|(mesh, names)| Skin { trim: names.iter().map(|f| trims.contains(&f.step)).collect(), mesh, names }).collect();
            let whole = skins.par_iter().with_max_len(1).all(|s| tight(&s.mesh));
            let thin = skins.par_iter().with_max_len(1).filter_map(|s| { let (d, f, p) = thinnest(&s.mesh, &s.trim)?; Some((d, *s.names.get(f)?, p)) }).collect::<Vec<_>>().into_iter().min_by(|a, b| a.0.total_cmp(&b.0));
            move |a: &mut App| if let Some(w) = a.works.iter_mut().find(|w| w.id == id) && w.no == no { w.checks = Some(Checks { closed: Some(whole), thin }); }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_stage::mesh::corner;
    /// A box from `lo` to `hi`, with its skin outwards or, as a hollow, inwards.
    fn cube(v: &mut Vec<app_stage::mesh::Corner>, tri: &mut Vec<[u32; 3]>, lo: [f64; 3], hi: [f64; 3], first: u32, hollow: bool) {
        for (f, (k, up)) in [(0, false), (0, true), (1, false), (1, true), (2, false), (2, true)].into_iter().enumerate() {
            let (a, b) = ((k + 1) % 3, (k + 2) % 3);
            let i = v.len() as u32;
            let mut n = [0.0; 3];
            n[k] = if up != hollow { 1.0 } else { -1.0 };
            for (x, y) in [(0, 0), (1, 0), (1, 1), (0, 1)] { let mut p = [0.0; 3]; p[k] = if up { hi[k] } else { lo[k] }; p[a] = if x == 1 { hi[a] } else { lo[a] }; p[b] = if y == 1 { hi[b] } else { lo[b] }; v.push(corner(Vec3::new(p[0], p[1], p[2]), Vec3::new(n[0], n[1], n[2]), first + f as u32)); }
            if up != hollow { tri.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]); } else { tri.extend([[i, i + 2, i + 1], [i, i + 3, i + 2]]); }
        }
    }
    #[test]
    fn the_thinnest_wall_of_a_box() {
        let (mut v, mut tri) = (vec![], vec![]);
        cube(&mut v, &mut tri, [0.0; 3], [60.0, 40.0, 20.0], 0, false);
        cube(&mut v, &mut tri, [3.0, 4.0, 1.5], [55.0, 35.0, 18.0], 6, true);
        let m = Mesh::new(v, tri, 12, vec![]);
        assert!(tight(&m));
        let (d, f, _) = thinnest(&m, &[]).unwrap();
        assert!((d - 1.5).abs() < 1e-3, "{d}");
        assert!([4, 10].contains(&f));
        // without the floor and its other side the next one counts
        let mut trim = vec![false; 12];
        (trim[4], trim[10]) = (true, true);
        assert!((thinnest(&m, &trim).unwrap().0 - 2.0).abs() < 1e-3);
    }
    #[test]
    fn a_hole_in_the_skin_is_seen() {
        let (mut v, mut tri) = (vec![], vec![]);
        cube(&mut v, &mut tri, [0.0; 3], [10.0; 3], 0, false);
        tri.pop();
        assert!(!tight(&Mesh::new(v, tri, 6, vec![])));
    }
}

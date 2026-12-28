//! Finds bodies that are the same shape somewhere else, so that a parts list counts screws and not "body 17".
use app_doc::app_joint::Place;
use app_doc::assembly::plain_name;
use kern_math::{Frame, Vec3};
use kern_occt::Body;

/// "magnet_12" and "magnet:12" are both a magnet.
pub fn one_of_many(n: &str) -> &str {
    let n = plain_name(n);
    let cut = n.trim_end_matches(|c: char| c.is_ascii_digit());
    match cut.strip_suffix(['_', ':', '-', '.']) { Some(a) if cut.len() < n.len() && !a.is_empty() => a, _ => n }
}

/// What tells a shape apart, wherever it stands: its middle, its volume and surface, and the middle and length of every edge.
pub struct Shape { mid: Vec3, volume: f64, area: f64, faces: usize, size: f64, edges: Vec<(Vec3, f64)> }
impl Shape {
    pub fn of(b: &Body) -> Option<Self> {
        let (m, e) = (b.mass().ok()?, b.edges().ok()?);
        let edges: Vec<(Vec3, f64)> = e.iter().map(|e| (e.mid - m.center, e.len)).collect();
        let size = edges.iter().map(|e| e.0.norm().max(e.1)).fold(1e-3, f64::max);
        Some(Self { mid: m.center, volume: m.volume, area: m.area, faces: b.faces().ok()?.len(), size, edges })
    }
    /// How `self` has to be moved to become `o`. A mirrored shape is another shape.
    pub fn onto(&self, o: &Self) -> Option<Place> {
        let tol = 1e-5 * self.size + 1e-5;
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-5 * a.abs().max(b.abs()) + 1e-9;
        if self.edges.len() != o.edges.len() || self.faces != o.faces || !near(self.volume, o.volume) || !near(self.area, o.area) { return None; }
        let same = |a: &(Vec3, f64), b: &(Vec3, f64)| (a.1 - b.1).abs() < tol && (a.0.norm() - b.0.norm()).abs() < tol;
        let twins = |a: &(Vec3, f64)| o.edges.iter().filter(|b| same(a, b)).count();
        // the edge with the fewest of its kind, away from the middle, says most about how it is turned
        let far = 1e-3 * self.size;
        let first = self.edges.iter().filter(|a| a.0.norm() > far).min_by_key(|a| twins(a));
        let Some(p) = first else { return self.edges.iter().all(|a| twins(a) > 0).then(|| Place { at: o.mid - self.mid, ..Place::HOME }) };
        let second = self.edges.iter().filter(|a| a.0.cross(p.0).norm() > far * p.0.norm()).min_by_key(|a| twins(a));
        let side = |z: Vec3| z.any_perp();
        for q in o.edges.iter().filter(|b| same(p, b)) {
            let others: Vec<Vec3> = match second { Some(s) => o.edges.iter().filter(|b| same(s, b) && ((b.0 - q.0).norm() - (s.0 - p.0).norm()).abs() < tol).map(|b| b.0).collect(), None => side(q.0).into_iter().collect() };
            let own = second.map(|s| s.0).or_else(|| side(p.0))?;
            for r in others {
                let (Some(a), Some(b)) = (Frame::new(self.mid, p.0, own), Frame::new(o.mid, q.0, r)) else { continue };
                let t = Place::from_frame(&a).transform().inverse().then(&Place::from_frame(&b).transform());
                let all = self.edges.iter().all(|e| { let at = t.point(self.mid + e.0) - o.mid; o.edges.iter().any(|b| (b.1 - e.1).abs() < tol && (b.0 - at).norm() < 3.0 * tol) });
                if all { return Place::from_transform(&t); }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shape(p: &[[f64; 4]], v: f64) -> Shape { let edges: Vec<(Vec3, f64)> = p.iter().map(|q| (Vec3::new(q[0], q[1], q[2]), q[3])).collect(); Shape { mid: Vec3::ZERO, volume: v, area: v, faces: 4, size: 20.0, edges } }

    #[test]
    fn the_same_shape_turned_is_found_and_a_mirrored_one_is_not() {
        let p = [[10.0, 0.0, 0.0, 3.0], [0.0, 7.0, 0.0, 4.0], [0.0, 0.0, 5.0, 6.0], [-4.0, -2.0, 1.0, 2.0]];
        let a = shape(&p, 100.0);
        let t = Place { at: Vec3::new(30.0, -4.0, 9.0), ..Place::turned(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0), 77.0).unwrap() };
        let mut b = shape(&p.map(|q| { let v = t.transform().direction(Vec3::new(q[0], q[1], q[2])); [v.x, v.y, v.z, q[3]] }), 100.0);
        b.mid = t.at;
        let f = a.onto(&b).expect("the same shape");
        for q in p { let q = Vec3::new(q[0], q[1], q[2]); assert!((f.point(q) - t.point(q)).norm() < 1e-6); }
        let m = shape(&p.map(|q| [-q[0], q[1], q[2], q[3]]), 100.0);
        assert!(a.onto(&m).is_none());
        assert!(a.onto(&shape(&p, 101.0)).is_none());
    }
}

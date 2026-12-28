//! The part cut into triangles small enough to show how it bends, with a value and a movement for each corner.
use app_solve::cells::P;
use app_stage::{Bent, Mesh};
use app_stage::mesh::EdgeLine;
use kern_math::Vec3;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Faces and lines are numbered as in the mesh it was made from. Each corner has a value and how it moves, x, y, z; `lines` has the same
/// for the places of all lines, one after another.
#[derive(Clone, Debug)]
pub struct Drawn { pub mesh: Arc<Mesh>, pub bent: Arc<Bent> }

/// Most triangles for one body.
const MOST: usize = 160_000;

pub fn finer(m: &Mesh, step: f64) -> Mesh {
    let mut step = step;
    loop { if let Some(m) = cut(m, step) { return m; } step *= 1.4; }
}
/// Every side longer than `step` is cut in the middle, the longest first: two triangles at one side then agree without knowing each other.
fn cut(m: &Mesh, step: f64) -> Option<Mesh> {
    let mut v = m.v.clone();
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    let mut done = vec![];
    let mut open = m.tri.clone();
    let far = |v: &[[f32; 7]], a: u32, b: u32| -> f64 { (0..3).map(|k| (v[a as usize][k] - v[b as usize][k]) as f64).map(|d| d * d).sum::<f64>().sqrt() };
    while let Some(t) = open.pop() {
        if done.len() + open.len() > MOST.max(m.tri.len() * 2) { return None; }
        let l = [far(&v, t[0], t[1]), far(&v, t[1], t[2]), far(&v, t[2], t[0])];
        let k = (0..3).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap_or(0);
        if l[k] <= step { done.push(t); continue; }
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let n = *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
            let (p, q) = (v[a as usize], v[b as usize]);
            let mut n = [p[3] + q[3], p[4] + q[4], p[5] + q[5]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
            n = n.map(|v| v / l);
            v.push([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0, n[0], n[1], n[2], p[6]]);
            v.len() as u32 - 1
        });
        open.push([a, n, c]);
        open.push([n, b, c]);
    }
    let edges = m.edges.iter().map(|e| {
        let mut pts = vec![];
        for w in e.pts.windows(2) { let n = (w[0].dist(w[1]) / step).ceil().max(1.0) as usize; for i in 0..n { pts.push(w[0].lerp(w[1], i as f64 / n as f64)); } }
        pts.extend(e.pts.last());
        EdgeLine { pts, sharp: e.sharp, faces: e.faces }
    }).collect();
    Some(Mesh::new(v, done, m.faces, edges))
}
impl Drawn {
    /// `at` says the value and the movement of a place, with the direction out of the material if it is known.
    pub fn new(m: &Mesh, step: f64, at: impl Fn(P, P) -> (f64, P) + Sync) -> Self {
        let mesh = Arc::new(finer(m, step));
        let four = |(s, u): (f64, P)| [s as f32, u[0] as f32, u[1] as f32, u[2] as f32];
        let v = mesh.v.par_iter().map(|c| four(at([c[0] as f64, c[1] as f64, c[2] as f64], [c[3] as f64, c[4] as f64, c[5] as f64]))).collect();
        let all: Vec<Vec3> = mesh.edges.iter().flat_map(|e| e.pts.iter().copied()).collect();
        let lines = all.par_iter().map(|q| four(at([q.x, q.y, q.z], [0.0; 3]))).collect();
        Self { mesh, bent: Arc::new(Bent::new(v, lines)) }
    }
    /// The highest and the lowest value on some faces.
    pub fn span(&self, face: u32) -> Option<(f64, f64)> { self.mesh.v.iter().zip(&self.bent.v).filter(|(c, _)| c[6].to_bits() == face).map(|(_, v)| v[0] as f64).fold(None, |r: Option<(f64, f64)>, v| Some(r.map_or((v, v), |r| (r.0.min(v), r.1.max(v))))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_stage::corner;
    /// Two triangles of different size at one side: every new corner on it belongs to both.
    #[test]
    fn no_gaps_where_faces_meet() {
        let p = |x: f64, y: f64| corner(Vec3::new(x, y, 0.0), Vec3::Z, 0);
        let m = Mesh::new(vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(-30.0, 9.0)], vec![[0, 1, 2], [0, 2, 3]], 1, vec![EdgeLine { pts: vec![Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0)], sharp: true, faces: [0, 0] }]);
        let f = finer(&m, 1.0);
        let mut sides: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &f.tri { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); *sides.entry((a.min(b), a.max(b))).or_default() += 1; } }
        let outer = sides.iter().filter(|s| *s.1 == 1).map(|(s, _)| f.at(s.0).dist(f.at(s.1))).sum::<f64>();
        let want = 10.0 + 10.0 + 40f64.hypot(1.0) + 30f64.hypot(9.0);
        assert!((outer - want).abs() < 1e-3, "{outer} {want}");
        assert_eq!(f.edges[0].pts.len(), 11);
    }
}

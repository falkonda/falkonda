//! A shape as triangles and edge lines. Every triangle knows its face, so that a face can be coloured and picked.
use kern_math::{Aabb3, Point3, Transform, Vec3};
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};

/// A corner as the graphics card takes it.
pub type Corner = [f32; 7];

#[derive(Clone, Debug, Default)]
pub struct EdgeLine { pub pts: Vec<Point3>, /** Drawn strongly: the faces meet at an angle. */ pub sharp: bool, pub faces: [u32; 2] }

#[derive(Debug)]
pub struct Mesh {
    /// Different for every mesh ever made, so that a copy on the graphics card can be found again.
    pub id: u64,
    /// The first mesh of this shape, and how that one is moved to come here. The graphics card keeps equal shapes once.
    pub kin: (u64, Transform),
    /// Place, direction out of the material, and the number of the face written as bits.
    pub v: Vec<Corner>,
    pub tri: Vec<[u32; 3]>,
    pub faces: usize,
    pub edges: Vec<EdgeLine>,
    pub bounds: Aabb3,
    pub(crate) tree: Vec<Bough>,
    pub(crate) order: Vec<u32>,
    /// The triangles by their face, made when somebody asks: where those of each face begin, and which they are.
    by: OnceLock<(Vec<u32>, Vec<u32>)>,
    /// The same shape for when it is small in the picture, if somebody made that: made of fewer pieces, and as `kin.0` stands. All of one
    /// kind share them.
    pub far: Arc<Far>,
}
/// First for what is less than [`FAR`]`[0]` points wide, then for what is less than `FAR[1]`.
pub type Far = [OnceLock<Mesh>; 2];
pub const FAR: [f64; 2] = [64.0, 16.0];

/// A box in the search tree; `n` triangles from `at`, or two boughs from `at` if `n` is 0.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bough { pub lo: [f32; 3], pub hi: [f32; 3], pub at: u32, pub n: u32 }

#[derive(Clone, Copy, Debug)]
pub struct Hit { pub t: f64, pub p: Point3, pub face: u32, pub normal: Vec3 }

#[derive(Clone, Copy, Debug)]
pub struct Ray { pub o: Point3, pub d: Vec3 }

/// What lies beyond a plane is cut away: `n * p > d`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut { pub n: Vec3, pub d: f64 }

/// Stands for the number of a face where a ray meets the cut itself.
pub const CAP: u32 = u32::MAX;

pub fn corner(p: Point3, n: Vec3, face: u32) -> Corner { [p.x as f32, p.y as f32, p.z as f32, n.x as f32, n.y as f32, n.z as f32, f32::from_bits(face)] }

impl Mesh {
    pub fn new(v: Vec<Corner>, tri: Vec<[u32; 3]>, faces: usize, edges: Vec<EdgeLine>) -> Self { let mut m = Self::bare(v, tri, faces, edges); m.grow(); m }
    /// Without its search tree: only to be looked at, the pointer goes through it.
    pub fn bare(v: Vec<Corner>, tri: Vec<[u32; 3]>, faces: usize, edges: Vec<EdgeLine>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let at = |c: &Corner| Point3::new(c[0] as f64, c[1] as f64, c[2] as f64);
        let mut bounds = Aabb3::from_points(v.iter().map(at));
        for e in &edges { bounds = bounds.union(Aabb3::from_points(e.pts.iter().copied())); }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        Self { id, kin: (id, Transform::IDENTITY), v, tri, faces, edges, bounds, tree: vec![], order: vec![], by: OnceLock::new(), far: Arc::default() }
    }
    /// The same shape in another place. `t` may turn and shift, nothing else.
    pub fn moved(&self, t: &Transform) -> Self {
        let p = |p: [f32; 3]| { let q = t.point(Point3::new(p[0] as f64, p[1] as f64, p[2] as f64)); [q.x as f32, q.y as f32, q.z as f32] };
        let v = self.v.iter().map(|c| { let (p, n) = (p([c[0], c[1], c[2]]), t.direction(Vec3::new(c[3] as f64, c[4] as f64, c[5] as f64))); [p[0], p[1], p[2], n.x as f32, n.y as f32, n.z as f32, c[6]] }).collect();
        let edges = self.edges.iter().map(|e| EdgeLine { pts: e.pts.iter().map(|p| t.point(*p)).collect(), ..*e }).collect();
        let mut m = Self { kin: (self.kin.0, self.kin.1.then(t)), far: self.far.clone(), tree: self.tree.clone(), order: self.order.clone(), ..Self::bare(v, self.tri.clone(), self.faces, edges) };
        m.fit();
        m
    }
    pub fn empty() -> Self { Self::new(vec![], vec![], 0, vec![]) }
    pub fn at(&self, i: u32) -> Point3 { let c = &self.v[i as usize]; Point3::new(c[0] as f64, c[1] as f64, c[2] as f64) }
    /// The triangles of a face. All faces one after the other take no longer than one look at all triangles.
    pub fn triangles_of(&self, face: u32) -> impl Iterator<Item = [Point3; 3]> + '_ {
        let of = |t: &[u32; 3]| self.v[t[0] as usize][6].to_bits();
        let (from, list) = self.by.get_or_init(|| {
            let mut from = vec![0u32; self.faces + 1];
            for t in &self.tri { if let Some(n) = from.get_mut(of(t) as usize + 1) { *n += 1; } }
            for i in 1..from.len() { from[i] += from[i - 1]; }
            let (mut next, mut list) = (from.clone(), vec![0; from[self.faces] as usize]);
            for (i, t) in self.tri.iter().enumerate() { let f = of(t) as usize; if f < self.faces { list[next[f] as usize] = i as u32; next[f] += 1; } }
            (from, list)
        });
        let mine = if (face as usize) < self.faces { &list[from[face as usize] as usize..from[face as usize + 1] as usize] } else { &[] };
        mine.iter().map(|i| self.tri[*i as usize].map(|i| self.at(i)))
    }
    pub fn face_of(&self, t: usize) -> u32 { self.v[self.tri[t][0] as usize][6].to_bits() }

    /// Sorts the triangles into boxes in boxes, halved at the middle of the longest side.
    fn grow(&mut self) {
        let n = self.tri.len();
        self.order = (0..n as u32).collect();
        if n == 0 { return; }
        let mid: Vec<[f32; 3]> = self.tri.iter().map(|t| std::array::from_fn(|k| (self.v[t[0] as usize][k] + self.v[t[1] as usize][k] + self.v[t[2] as usize][k]) / 3.0)).collect();
        self.tree.push(Bough { lo: [0.0; 3], hi: [0.0; 3], at: 0, n: n as u32 });
        let mut open = vec![0usize];
        while let Some(i) = open.pop() {
            let (at, count) = (self.tree[i].at as usize, self.tree[i].n as usize);
            let (mut lo, mut hi, mut a, mut b) = ([f32::MAX; 3], [f32::MIN; 3], [f32::MAX; 3], [f32::MIN; 3]);
            for t in &self.order[at..at + count] {
                for c in self.tri[*t as usize] { for k in 0..3 { lo[k] = lo[k].min(self.v[c as usize][k]); hi[k] = hi[k].max(self.v[c as usize][k]); } }
                for k in 0..3 { a[k] = a[k].min(mid[*t as usize][k]); b[k] = b[k].max(mid[*t as usize][k]); }
            }
            (self.tree[i].lo, self.tree[i].hi) = (lo, hi);
            if count <= 4 { continue; }
            let k = (0..3).max_by(|x, y| (b[*x] - a[*x]).total_cmp(&(b[*y] - a[*y]))).unwrap_or(0);
            let half = (a[k] + b[k]) / 2.0;
            let part = &mut self.order[at..at + count];
            let mut m = 0;
            for j in 0..count { if mid[part[j] as usize][k] < half { part.swap(m, j); m += 1; } }
            if m == 0 || m == count { m = count / 2; part.select_nth_unstable_by(m, |x, y| mid[*x as usize][k].total_cmp(&mid[*y as usize][k])); }
            let kids = self.tree.len();
            self.tree.push(Bough { lo, hi, at: at as u32, n: m as u32 });
            self.tree.push(Bough { lo, hi, at: (at + m) as u32, n: (count - m) as u32 });
            (self.tree[i].at, self.tree[i].n) = (kids as u32, 0);
            open.extend([kids, kids + 1]);
        }
    }

    /// The boxes anew after all corners were moved, the inner ones first. They hold the same triangles as before.
    fn fit(&mut self) {
        for i in (0..self.tree.len()).rev() {
            let b = self.tree[i];
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            let mut take = |p: [f32; 3], q: [f32; 3]| for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(q[k]); };
            if b.n == 0 { for k in [b.at, b.at + 1] { let k = &self.tree[k as usize]; take(k.lo, k.hi); } }
            else { for t in &self.order[b.at as usize..(b.at + b.n) as usize] { for c in self.tri[*t as usize] { let c = &self.v[c as usize]; let p = [c[0], c[1], c[2]]; take(p, p); } } }
            (self.tree[i].lo, self.tree[i].hi) = (lo, hi);
        }
    }

    /// The triangles whose box a plane goes through.
    pub(crate) fn across(&self, c: Cut) -> Vec<u32> {
        let mut out = vec![];
        let mut open = if self.tree.is_empty() { vec![] } else { vec![0u32] };
        while let Some(i) = open.pop() {
            let b = &self.tree[i as usize];
            let (mut lo, mut hi) = (-c.d, -c.d);
            for (k, n) in [c.n.x, c.n.y, c.n.z].into_iter().enumerate() { let (p, q) = (n * b.lo[k] as f64, n * b.hi[k] as f64); lo += p.min(q); hi += p.max(q); }
            if lo > 1e-6 || hi < -1e-6 { continue; }
            if b.n == 0 { open.extend([b.at, b.at + 1]); } else { out.extend(&self.order[b.at as usize..(b.at + b.n) as usize]); }
        }
        out
    }

    /// The place of the skin that is closest to `p`, and how far that is, if it is closer than `most`.
    pub fn near(&self, p: Point3, most: f64) -> Option<(f64, Point3)> {
        if self.tree.is_empty() || most <= 0.0 { return None; }
        let gap = |b: &Bough| { let mut s = 0.0; for (v, lo, hi) in [(p.x, b.lo[0], b.hi[0]), (p.y, b.lo[1], b.hi[1]), (p.z, b.lo[2], b.hi[2])] { let d = (lo as f64 - v).max(v - hi as f64).max(0.0); s += d * d; } s };
        let (mut best, mut found) = (most * most, None);
        let mut open = vec![0u32];
        while let Some(i) = open.pop() {
            let b = &self.tree[i as usize];
            if gap(b) >= best { continue; }
            if b.n == 0 {
                let (x, y) = (gap(&self.tree[b.at as usize]), gap(&self.tree[b.at as usize + 1]));
                open.extend(if x < y { [b.at + 1, b.at] } else { [b.at, b.at + 1] });
                continue;
            }
            for t in &self.order[b.at as usize..(b.at + b.n) as usize] {
                let [a, b, c] = self.tri[*t as usize].map(|c| self.at(c));
                let q = beside(p, a, b, c);
                let d = (q - p).norm2();
                if d < best { (best, found) = (d, Some(q)); }
            }
        }
        found.map(|q| (best.sqrt(), q))
    }

    /// The first triangle a ray meets, from either side. Where material is cut open it ends on the cut: its face is [`CAP`].
    pub fn ray(&self, r: Ray, cut: Option<Cut>) -> Option<Hit> {
        if self.tree.is_empty() { return None; }
        let inv = Vec3::new(1.0 / r.d.x, 1.0 / r.d.y, 1.0 / r.d.z);
        let into = |b: &Bough, best: f64| {
            let (mut a, mut z) = (0.0f64, best);
            for (o, i, lo, hi) in [(r.o.x, inv.x, b.lo[0], b.hi[0]), (r.o.y, inv.y, b.lo[1], b.hi[1]), (r.o.z, inv.z, b.lo[2], b.hi[2])] {
                let (p, q) = ((lo as f64 - 1e-4 - o) * i, (hi as f64 + 1e-4 - o) * i);
                a = a.max(p.min(q));
                z = z.min(p.max(q));
            }
            (a <= z).then_some(a)
        };
        let (mut best, mut out) = (f64::INFINITY, None);
        let mut open = vec![0u32];
        while let Some(i) = open.pop() {
            let b = &self.tree[i as usize];
            if into(b, best).is_none() { continue; }
            if b.n == 0 {
                let (x, y) = (into(&self.tree[b.at as usize], best), into(&self.tree[b.at as usize + 1], best));
                // the nearer one is looked at first
                match (x, y) { (Some(p), Some(q)) if p <= q => open.extend([b.at + 1, b.at]), (Some(_), Some(_)) => open.extend([b.at, b.at + 1]), (Some(_), None) => open.push(b.at), (None, Some(_)) => open.push(b.at + 1), _ => {} }
                continue;
            }
            for t in &self.order[b.at as usize..(b.at + b.n) as usize] {
                let [p, q, s] = self.tri[*t as usize].map(|c| self.at(c));
                let (e1, e2) = (q - p, s - p);
                let h = r.d.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1e-14 { continue; }
                let v = r.o - p;
                let u = v.dot(h) / det;
                if !(-1e-9..=1.0 + 1e-9).contains(&u) { continue; }
                let w = v.cross(e1);
                let k = r.d.dot(w) / det;
                if k < -1e-9 || u + k > 1.0 + 1e-9 { continue; }
                let far = e2.dot(w) / det;
                if far <= 1e-6 || far >= best { continue; }
                let at = r.o + r.d * far;
                if cut.is_some_and(|c| at.dot(c.n) > c.d) { continue; }
                best = far;
                out = Some(Hit { t: far, p: at, face: self.face_of(*t as usize), normal: e1.cross(e2).normalized().unwrap_or(Vec3::Z) });
            }
        }
        // whoever comes out of the material without having gone in went in through the cut
        if let (Some(c), Some(h)) = (cut, &out) && h.normal.dot(r.d) > 0.0 && r.d.dot(c.n) < 0.0 {
            let t = (c.d - r.o.dot(c.n)) / r.d.dot(c.n);
            if t > 0.0 && t < h.t { return Some(Hit { t, p: r.o + r.d * t, face: CAP, normal: c.n }); }
        }
        out
    }
}

/// The place of a triangle that is closest to `p`.
fn beside(p: Point3, a: Point3, b: Point3, c: Point3) -> Point3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let n = ab.cross(ac);
    let nn = n.norm2();
    if nn > 0.0 {
        let (v, w) = (ap.cross(ac).dot(n) / nn, ab.cross(ap).dot(n) / nn);
        if v >= 0.0 && w >= 0.0 && v + w <= 1.0 { return p - n * (ap.dot(n) / nn); }
    }
    let side = |a: Point3, b: Point3| { let d = b - a; let t = if d.norm2() > 0.0 { ((p - a).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; a + d * t };
    let l = [side(a, b), side(b, c), side(c, a)];
    let far = |q: &Point3| (*q - p).norm2();
    if far(&l[0]) <= far(&l[1]) && far(&l[0]) <= far(&l[2]) { l[0] } else if far(&l[1]) <= far(&l[2]) { l[1] } else { l[2] }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A box from the origin, faces in the order -x +x -y +y -z +z.
    pub fn block(w: f64, d: f64, h: f64) -> Mesh {
        let (mut v, mut tri) = (vec![], vec![]);
        let size = Vec3::new(w, d, h);
        for (f, (n, a, b)) in [(-Vec3::X, Vec3::Z, Vec3::Y), (Vec3::X, Vec3::Y, Vec3::Z), (-Vec3::Y, Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z, Vec3::X), (-Vec3::Z, Vec3::Y, Vec3::X), (Vec3::Z, Vec3::X, Vec3::Y)].into_iter().enumerate() {
            let at = |s: f64, t: f64| { let q = a * s + b * t + if f % 2 == 1 { n } else { Vec3::ZERO }; Point3::new(q.x * size.x, q.y * size.y, q.z * size.z) };
            let i = v.len() as u32;
            v.extend([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(s, t)| corner(at(s, t), n, f as u32)));
            tri.extend([[i, i + 1, i + 2], [i, i + 2, i + 3]]);
        }
        Mesh::new(v, tri, 6, vec![EdgeLine { pts: vec![Point3::new(0.0, 0.0, h), Point3::new(w, 0.0, h)], sharp: true, faces: [2, 5] }])
    }

    #[test]
    fn the_closest_place_on_the_skin() {
        let m = block(60.0, 40.0, 20.0);
        let near = |x: f64, y: f64, z: f64, most: f64| m.near(Point3::new(x, y, z), most);
        // above a face, beside an edge, beyond a corner, and inside
        for (p, d, q) in [((30.0, 11.0, 25.0), 5.0, (30.0, 11.0, 20.0)), ((63.0, 11.0, 24.0), 5.0, (60.0, 11.0, 20.0)), ((-2.0, -3.0, -6.0), 7.0, (0.0, 0.0, 0.0)), ((30.0, 38.5, 10.0), 1.5, (30.0, 40.0, 10.0))] {
            let (e, r) = near(p.0, p.1, p.2, 100.0).unwrap();
            assert!((e - d).abs() < 1e-6 && r.dist(Point3::new(q.0, q.1, q.2)) < 1e-6, "{p:?}: {e} {r:?}");
        }
        assert!(near(30.0, 11.0, 25.0, 4.9).is_none() && near(30.0, 11.0, 25.0, 5.1).is_some());
    }

    /// A pipe on the ground around the z axis, its walls of `n` flat strips: outside, inside, under and top.
    pub fn pipe(big: f64, small: f64, h: f64, n: u32) -> Mesh {
        let (mut v, mut tri) = (vec![], vec![]);
        let at = |r: f64, i: u32, z: f64| { let a = (i % n) as f64 / n as f64 * std::f64::consts::TAU; Point3::new(r * a.cos(), r * a.sin(), z) };
        let mut quad = |p: [Point3; 4], f: u32| {
            let k = v.len() as u32;
            let m = (p[1] - p[0]).cross(p[2] - p[0]).normalized().unwrap();
            v.extend(p.map(|p| corner(p, m, f)));
            tri.extend([[k, k + 1, k + 2], [k, k + 2, k + 3]]);
        };
        for i in 0..n {
            quad([at(big, i, 0.0), at(big, i + 1, 0.0), at(big, i + 1, h), at(big, i, h)], 0);
            quad([at(small, i + 1, 0.0), at(small, i, 0.0), at(small, i, h), at(small, i + 1, h)], 1);
            quad([at(small, i, 0.0), at(small, i + 1, 0.0), at(big, i + 1, 0.0), at(big, i, 0.0)], 2);
            quad([at(big, i, h), at(big, i + 1, h), at(small, i + 1, h), at(small, i, h)], 3);
        }
        Mesh::new(v, tri, 4, vec![])
    }

    #[test]
    fn a_ray_finds_the_nearest_face() {
        let m = block(10.0, 20.0, 5.0);
        let h = m.ray(Ray { o: Point3::new(3.0, 4.0, 50.0), d: -Vec3::Z }, None).unwrap();
        assert_eq!((h.face, h.t), (5, 45.0));
        assert!((h.normal - Vec3::Z).norm() < 1e-12);
        let h = m.ray(Ray { o: Point3::new(3.0, 4.0, 50.0), d: -Vec3::Z }, Some(Cut { n: Vec3::Z, d: 2.0 })).unwrap();
        assert_eq!((h.face, h.p.z, h.t), (CAP, 2.0, 48.0), "inside the material the cut itself is in the way");
        assert!(m.ray(Ray { o: Point3::new(30.0, 4.0, 50.0), d: -Vec3::Z }, None).is_none());
    }

    #[test]
    fn a_moved_shape_is_found_where_it_is() {
        let t = Transform::rotation(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.3, 1.0, 0.2), 0.8).unwrap();
        let (a, back) = (pipe(20.0, 12.0, 30.0, 48), t.inverse());
        let b = a.moved(&t);
        assert_eq!((b.kin.0, b.tri.len()), (a.id, a.tri.len()));
        let mut hits = 0;
        for k in 0..400 {
            let (x, y) = (k as f64 * 0.37, k as f64 * 0.113);
            let r = Ray { o: Vec3::new(x.sin() * y.cos(), x.sin() * y.sin(), x.cos()) * 90.0, d: Vec3::new(0.0, 0.0, 1.0) };
            let r = Ray { d: (Vec3::new((k % 7) as f64 * 4.0 - 12.0, (k % 5) as f64 * 5.0 - 10.0, (k % 3) as f64 * 9.0) - r.o).normalized().unwrap(), ..r };
            let (p, q) = (b.ray(r, None), a.ray(Ray { o: back.point(r.o), d: back.direction(r.d) }, None));
            match (p, q) { (Some(p), Some(q)) => { hits += 1; assert!((p.t - q.t).abs() < 1e-3 && p.face == q.face); } (p, q) => assert_eq!(p.is_some(), q.is_some()) }
        }
        assert!(hits > 200, "{hits}");
    }

    #[test]
    fn the_tree_agrees_with_trying_all() {
        // a ball of many triangles
        let (mut v, mut tri, n) = (vec![], vec![], 40u32);
        for i in 0..=n { for j in 0..=n { let (a, b) = (i as f64 / n as f64 * std::f64::consts::PI, j as f64 / n as f64 * std::f64::consts::TAU); let p = Vec3::new(a.sin() * b.cos(), a.sin() * b.sin(), a.cos()); v.push(corner(p * 10.0, p, i)); } }
        for i in 0..n { for j in 0..n { let a = i * (n + 1) + j; tri.extend([[a, a + n + 1, a + 1], [a + 1, a + n + 1, a + n + 2]]); } }
        let m = Mesh::new(v, tri, n as usize + 1, vec![]);
        for k in 0..500 {
            let (a, b) = (k as f64 * 0.37, k as f64 * 0.113);
            let o = Vec3::new(a.sin() * b.cos(), a.sin() * b.sin(), a.cos()) * 30.0;
            let d = (Vec3::new((k % 7) as f64 - 3.0, (k % 5) as f64 - 2.0, (k % 3) as f64 - 1.0) * 1.5 - o).normalized().unwrap();
            let h = m.ray(Ray { o, d }, None).unwrap();
            assert!((h.p.norm() - 10.0).abs() < 0.05 && h.t < 30.0, "{h:?}");
        }
    }

    #[test]
    fn every_face_knows_its_triangles() {
        for m in [block(3.0, 2.0, 1.0), pipe(5.0, 3.0, 4.0, 24), block(3.0, 2.0, 1.0).moved(&Transform::translation(Vec3::X)), Mesh::empty()] {
            for f in (0..m.faces as u32 + 2).chain([CAP]) {
                let all: Vec<_> = (0..m.tri.len()).filter(|t| m.face_of(*t) == f).map(|t| m.tri[t].map(|i| m.at(i))).collect();
                assert_eq!(m.triangles_of(f).collect::<Vec<_>>(), all);
            }
        }
    }
}

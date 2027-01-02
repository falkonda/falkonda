//! How heavy a link is, and how hard it is to turn.
use crate::Shape;
use app_joint::Place;
use kern_math::Vec3;
use std::f64::consts::PI;

/// Mass in kg, its middle in metres, and what a turn about the middle has to move in kg m²: xx, yy, zz, xy, xz, yz, along the axes of
/// the link.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heavy { pub mass: f64, pub middle: Vec3, pub about: [f64; 6] }

type M = [[f64; 3]; 3];
fn table(a: &[f64; 6]) -> M { [[a[0], a[3], a[4]], [a[3], a[1], a[5]], [a[4], a[5], a[2]]] }
fn six(m: &M) -> [f64; 6] { [m[0][0], m[1][1], m[2][2], (m[0][1] + m[1][0]) / 2.0, (m[0][2] + m[2][0]) / 2.0, (m[1][2] + m[2][1]) / 2.0] }
fn rows(p: &Place) -> M { let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| p.dir(a)); [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]] }

impl Heavy {
    /// Seen from outside of something that stands at `p`.
    pub fn moved(&self, p: &Place) -> Self {
        if p.turn == Place::HOME.turn { return Self { middle: self.middle + p.at, ..*self }; }
        let (r, m) = (rows(p), table(&self.about));
        let mut o = [[0.0; 3]; 3];
        for (i, row) in o.iter_mut().enumerate() { for (j, o) in row.iter_mut().enumerate() { for k in 0..3 { for l in 0..3 { *o += r[i][k] * m[k][l] * r[j][l]; } } } }
        Self { mass: self.mass, middle: p.point(self.middle), about: six(&o) }
    }
    /// Along the axes in which it has no products, as a place of them, and the three numbers there.
    pub fn main_axes(&self) -> (Place, [f64; 3]) {
        // turned again and again until nothing is left beside the diagonal (Jacobi)
        let (mut m, mut v) = (table(&self.about), [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0f64]]);
        for _ in 0..60 {
            let (i, j) = [(0, 1), (0, 2), (1, 2)].into_iter().max_by(|a, b| m[a.0][a.1].abs().total_cmp(&m[b.0][b.1].abs())).unwrap_or((0, 1));
            if m[i][j].abs() <= 1e-17 * (m[i][i].abs() + m[j][j].abs()) { break; }
            let t = (m[j][j] - m[i][i]) / (2.0 * m[i][j]);
            let t = if t >= 0.0 { 1.0 } else { -1.0 } / (t.abs() + (t * t + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for k in 0..3 { let (a, b) = (m[k][i], m[k][j]); (m[k][i], m[k][j]) = (c * a - s * b, s * a + c * b); }
            for k in 0..3 { let (a, b) = (m[i][k], m[j][k]); (m[i][k], m[j][k]) = (c * a - s * b, s * a + c * b); }
            for r in &mut v { let (a, b) = (r[i], r[j]); (r[i], r[j]) = (c * a - s * b, s * a + c * b); }
        }
        let col = |k: usize| Vec3::new(v[0][k], v[1][k], v[2][k]);
        let z = col(0).cross(col(1));
        let p = kern_math::Frame::new(self.middle, z, col(0)).map_or(Place { at: self.middle, ..Place::HOME }, |f| Place::from_frame(&f));
        (p, [m[0][0], m[1][1], m[2][2]])
    }
    pub fn plus(&self, o: &Self) -> Self {
        let mass = self.mass + o.mass;
        if !(mass > 0.0) { return *self; }
        let middle = (self.middle * self.mass + o.middle * o.mass) / mass;
        let mut about = [0.0; 6];
        for h in [self, o] {
            let (d, k) = (h.middle - middle, h.mass);
            let far = [d.y * d.y + d.z * d.z, d.x * d.x + d.z * d.z, d.x * d.x + d.y * d.y, -d.x * d.y, -d.x * d.z, -d.y * d.z];
            for ((a, b), f) in about.iter_mut().zip(h.about).zip(far) { *a += b + k * f; }
        }
        Self { mass, middle, about }
    }
    pub fn times(&self, f: f64) -> Self { Self { mass: self.mass * f, about: self.about.map(|a| a * f), ..*self } }
    /// What a shape of this density weighs, in kg for each m³. Meshes need their triangles, see [`Heavy::of_triangles`].
    pub fn of_shape(s: &Shape, density: f64) -> Option<Self> {
        let (m, d) = match *s {
            Shape::Box([x, y, z]) => { let m = density * x * y * z; (m, [m / 12.0 * (y * y + z * z), m / 12.0 * (x * x + z * z), m / 12.0 * (x * x + y * y)]) }
            Shape::Cylinder { r, l } => { let m = density * PI * r * r * l; let q = m * (3.0 * r * r + l * l) / 12.0; (m, [q, q, m * r * r / 2.0]) }
            Shape::Ball { r } => { let m = density * 4.0 / 3.0 * PI * r.powi(3); (m, [0.4 * m * r * r; 3]) }
            Shape::Ellipsoid([a, b, c]) => { let m = density * 4.0 / 3.0 * PI * a * b * c; (m, [m / 5.0 * (b * b + c * c), m / 5.0 * (a * a + c * c), m / 5.0 * (a * a + b * b)]) }
            Shape::Capsule { r, l } => {
                let (tube, ball) = (density * PI * r * r * l, density * 4.0 / 3.0 * PI * r.powi(3));
                // each half of the ball has its middle 3/8 r away from where it was cut
                let q = tube * (3.0 * r * r + l * l) / 12.0 + ball * (0.4 * r * r + 3.0 / 8.0 * r * l + l * l / 4.0);
                (tube + ball, [q, q, tube * r * r / 2.0 + 0.4 * ball * r * r])
            }
            Shape::Mesh { .. } => return None,
        };
        Some(Self { mass: m, middle: Vec3::ZERO, about: [d[0], d[1], d[2], 0.0, 0.0, 0.0] })
    }
    /// Something closed that is made of triangles. None if it has no inside.
    pub fn of_triangles(t: impl IntoIterator<Item = [Vec3; 3]>, density: f64) -> Option<Self> {
        let (mut o, mut v, mut c, mut s) = (None, 0.0, Vec3::ZERO, [0.0; 6]);
        for t in t {
            let o = *o.get_or_insert(t[0]);
            let [a, b, d] = t.map(|p| p - o);
            // a pyramid from there to the triangle, six times its volume
            let w = a.dot(b.cross(d));
            let m = a + b + d;
            v += w;
            c = c + m * w;
            let two = |f: fn(Vec3) -> f64, g: fn(Vec3) -> f64| (f(a) * g(a) + f(b) * g(b) + f(d) * g(d) + f(m) * g(m)) * w;
            let all = [two(|p| p.x, |p| p.x), two(|p| p.y, |p| p.y), two(|p| p.z, |p| p.z), two(|p| p.x, |p| p.y), two(|p| p.x, |p| p.z), two(|p| p.y, |p| p.z)];
            for (s, a) in s.iter_mut().zip(all) { *s += a; }
        }
        let o = o?;
        if !(v.abs() > 1e-18 && v.is_finite()) { return None; }
        let at = c / (4.0 * v);
        let [xx, yy, zz, xy, xz, yz] = s.map(|s| s / (20.0 * v));
        let (xx, yy, zz) = (xx - at.x * at.x, yy - at.y * at.y, zz - at.z * at.z);
        let about = [yy + zz, xx + zz, xx + yy, at.x * at.y - xy, at.x * at.z - xz, at.y * at.z - yz];
        let mass = density * v.abs() / 6.0;
        Some(Self { mass, middle: o + at, about: about.map(|a| a * mass) })
    }
    /// The way MuJoCo weighs a mesh of which nobody said how: each triangle is a pyramid to the middle of all, and counts as full even where
    /// it lies outside. A hollow thing comes out too heavy so, but that is what its models were made with.
    pub fn as_mujoco(t: &[[Vec3; 3]], density: f64) -> Option<Self> {
        let area = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).norm() / 2.0;
        let whole: f64 = t.iter().map(area).sum();
        if !(whole > 0.0) { return None; }
        let around = t.iter().fold(Vec3::ZERO, |s, t| s + (t[0] + t[1] + t[2]) / 3.0 * area(t)) / whole;
        let (mut v, mut c) = (0.0, Vec3::ZERO);
        for t in t { let [a, b, d] = t.map(|p| p - around); let w = a.dot(b.cross(d)).abs() / 6.0; v += w; c = c + (a + b + d) * (w / 4.0); }
        if !(v > 1e-18) { return None; }
        let middle = around + c / v;
        // and all of it once more from there
        let (mut v, mut s) = (0.0, [0.0; 6]);
        for t in t {
            let [a, b, d] = t.map(|p| p - middle);
            let w = a.dot(b.cross(d)).abs() / 6.0;
            v += w;
            let m = a + b + d;
            let two = |f: fn(Vec3) -> f64, g: fn(Vec3) -> f64| (f(a) * g(a) + f(b) * g(b) + f(d) * g(d) + f(m) * g(m)) * w / 20.0;
            for (s, a) in s.iter_mut().zip([two(|p| p.x, |p| p.x), two(|p| p.y, |p| p.y), two(|p| p.z, |p| p.z), two(|p| p.x, |p| p.y), two(|p| p.x, |p| p.z), two(|p| p.y, |p| p.z)]) { *s += a; }
        }
        let [xx, yy, zz, xy, xz, yz] = s.map(|s| s * density);
        Some(Self { mass: v * density, middle, about: [yy + zz, xx + zz, xx + yy, -xy, -xz, -yz] })
    }
    /// Only its skin, so heavy for each m².
    pub fn of_skin(t: &[[Vec3; 3]], density: f64) -> Option<Self> {
        let (mut m, mut c, mut s) = (0.0, Vec3::ZERO, [0.0; 6]);
        let o = t.first()?[0];
        for t in t {
            let w = density * (t[1] - t[0]).cross(t[2] - t[0]).norm() / 2.0;
            let [a, b, d] = t.map(|p| p - o);
            let k = a + b + d;
            m += w;
            c = c + k * (w / 3.0);
            let two = |f: fn(Vec3) -> f64, g: fn(Vec3) -> f64| (f(a) * g(a) + f(b) * g(b) + f(d) * g(d) + f(k) * g(k)) * w / 12.0;
            for (s, a) in s.iter_mut().zip([two(|p| p.x, |p| p.x), two(|p| p.y, |p| p.y), two(|p| p.z, |p| p.z), two(|p| p.x, |p| p.y), two(|p| p.x, |p| p.z), two(|p| p.y, |p| p.z)]) { *s += a; }
        }
        if !(m > 0.0) { return None; }
        let c = c / m;
        let [xx, yy, zz, xy, xz, yz] = s;
        let (xx, yy, zz) = (xx - m * c.x * c.x, yy - m * c.y * c.y, zz - m * c.z * c.z);
        Some(Self { mass: m, middle: o + c, about: [yy + zz, xx + zz, xx + yy, m * c.x * c.y - xy, m * c.x * c.z - xz, m * c.y * c.z - yz] })
    }
    /// The nearest that a real thing can be, for simulators that refuse everything else. None if it is one.
    pub fn mended(&self) -> Option<Self> {
        if self.real() { return None; }
        let (p, mut i) = self.main_axes();
        let most = i.iter().copied().fold(0.0, f64::max);
        // nothing at all: a ball as dense as water
        let ball = 0.4 * self.mass * (3.0 * self.mass / (4.0 * PI * 1000.0)).powf(2.0 / 3.0);
        for v in &mut i { *v = v.max(if most > 1e-6 * ball { 1e-4 * most } else { ball }); }
        let big = (0..3).max_by(|a, b| i[*a].total_cmp(&i[*b])).unwrap_or(0);
        let much = 2.0 * i[big] - i.iter().sum::<f64>();
        // a little more than needed, so that rounding does not break it again
        if much > 0.0 { let e = much / 3.0 + 1e-9 * i[big]; for (k, v) in i.iter_mut().enumerate() { *v += if k == big { -e } else { e }; } }
        Some(Self { mass: self.mass, middle: Vec3::ZERO, about: [i[0], i[1], i[2], 0.0, 0.0, 0.0] }.moved(&p))
    }
    /// Whether a real thing can be so: positive, and no turn harder than the other two together.
    pub fn real(&self) -> bool {
        let (_, d) = self.main_axes();
        let e = 1e-6 * d.iter().map(|v| v.abs()).sum::<f64>();
        self.mass > 0.0 && d.iter().all(|v| *v > -e) && (0..3).all(|i| d[i] <= d[(i + 1) % 3] + d[(i + 2) % 3] + e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: &Heavy, b: &Heavy, e: f64) { assert!((a.mass - b.mass).abs() < e && a.middle.dist(b.middle) < e && a.about.iter().zip(b.about).all(|(a, b)| (a - b).abs() < e), "{a:?}\n{b:?}"); }
    #[test]
    fn it_turns_there_and_back() {
        let h = Heavy::of_shape(&Shape::Box([0.1, 0.2, 0.4]), 1000.0).unwrap();
        let p = Place { at: Vec3::new(0.3, -0.1, 0.2), ..Place::turned(Vec3::ZERO, Vec3::new(1.0, 2.0, -0.5), 71.0).unwrap() };
        near(&h.moved(&p).moved(&p.inverse()), &h, 1e-14);
        let (q, d) = h.moved(&p).main_axes();
        near(&Heavy { about: [d[0], d[1], d[2], 0.0, 0.0, 0.0], middle: Vec3::ZERO, ..h }.moved(&q), &h.moved(&p), 1e-14);
        assert!(h.real() && !Heavy { about: [1.0, 1.0, 3.0, 0.0, 0.0, 0.0], ..h }.real());
    }
    #[test]
    fn two_halves_are_one() {
        let half = Heavy::of_shape(&Shape::Box([0.1, 0.2, 0.2]), 1000.0).unwrap();
        let up = |z| Place { at: Vec3::new(0.0, 0.0, z), ..Place::HOME };
        near(&half.moved(&up(0.1)).plus(&half.moved(&up(-0.1))), &Heavy::of_shape(&Shape::Box([0.1, 0.2, 0.4]), 1000.0).unwrap(), 1e-15);
        // a capsule without a middle is a ball, and a long one nearly a rod
        near(&Heavy::of_shape(&Shape::Capsule { r: 0.1, l: 0.0 }, 900.0).unwrap(), &Heavy::of_shape(&Shape::Ball { r: 0.1 }, 900.0).unwrap(), 1e-15);
        near(&Heavy::of_shape(&Shape::Ellipsoid([0.1; 3]), 900.0).unwrap(), &Heavy::of_shape(&Shape::Ball { r: 0.1 }, 900.0).unwrap(), 1e-15);
    }
    #[test]
    fn triangles_weigh_what_the_shape_weighs() {
        let c = |i: usize| Vec3::new(if i & 1 > 0 { 0.6 } else { 0.5 }, if i & 2 > 0 { 0.2 } else { 0.0 }, if i & 4 > 0 { 0.4 } else { 0.0 });
        let t = [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]];
        let h = Heavy::of_triangles(t.map(|t| t.map(c)), 1000.0).unwrap();
        near(&h, &Heavy::of_shape(&Shape::Box([0.1, 0.2, 0.4]), 1000.0).unwrap().moved(&Place { at: Vec3::new(0.55, 0.1, 0.2), ..Place::HOME }), 1e-13);
    }
}

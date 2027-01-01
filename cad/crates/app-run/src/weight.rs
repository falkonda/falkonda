//! How heavy things are, and how hard they are to turn.

use app_joint::{Place, Vec3};

/// The mass of something: how much, where its middle is, and how it is spread around that.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weight {
    pub grams: f64,
    /// In mm.
    pub middle: Vec3,
    /// What a turn about the middle has to move, in g·mm²: about x, y and z, and the products xy, yz and zx with a minus.
    pub about: [f64; 6],
}

impl Weight {
    /// All of it in one point.
    pub fn point(grams: f64, at: Vec3) -> Self { Self { grams, middle: at, about: [0.0; 6] } }
    /// A box around `at`, its sides along the axes.
    pub fn block(grams: f64, size: Vec3, at: Vec3) -> Self {
        let (x, y, z) = (size.x * size.x, size.y * size.y, size.z * size.z);
        let k = grams / 12.0;
        Self { grams, middle: at, about: [k * (y + z), k * (x + z), k * (x + y), 0.0, 0.0, 0.0] }
    }
    /// Something closed whose surface is made of triangles, all of them seen the same way round from outside. `None` if they enclose
    /// nothing.
    pub fn solid(triangles: impl IntoIterator<Item = [Vec3; 3]>, grams: f64) -> Option<Self> {
        // everything is measured from the first corner: far from the origin nothing gets lost by that
        let (mut o, mut v, mut c, mut s) = (None, 0.0, Vec3::ZERO, [0.0; 6]);
        for t in triangles {
            let o = *o.get_or_insert(t[0]);
            let [a, b, d] = t.map(|p| p - o);
            // a pyramid from there to the triangle, six times its volume
            let w = a.dot(b.cross(d));
            v += w;
            let m = a + b + d;
            c = c + m * w;
            let two = |f: fn(Vec3) -> f64, g: fn(Vec3) -> f64| (f(a) * g(a) + f(b) * g(b) + f(d) * g(d) + f(m) * g(m)) * w;
            for (s, add) in s.iter_mut().zip([two(|p| p.x, |p| p.x), two(|p| p.y, |p| p.y), two(|p| p.z, |p| p.z), two(|p| p.x, |p| p.y), two(|p| p.y, |p| p.z), two(|p| p.z, |p| p.x)]) { *s += add; }
        }
        let o = o?;
        if !(v.abs() > 0.0 && v.is_finite()) { return None; }
        let at = c / (4.0 * v);
        // ∫xx and so on about the middle, for one gram
        let [xx, yy, zz, xy, yz, zx] = s.map(|s| s / (20.0 * v));
        let (xx, yy, zz) = (xx - at.x * at.x, yy - at.y * at.y, zz - at.z * at.z);
        let (xy, yz, zx) = (xy - at.x * at.y, yz - at.y * at.z, zx - at.z * at.x);
        Some(Self { grams, middle: o + at, about: [yy + zz, xx + zz, xx + yy, -xy, -yz, -zx].map(|i| i * grams) })
    }
    /// Both together.
    pub fn plus(&self, o: &Self) -> Self {
        let grams = self.grams + o.grams;
        if !(grams > 0.0) { return Self::default(); }
        let middle = (self.middle * self.grams + o.middle * o.grams) / grams;
        let mut about = [0.0; 6];
        for w in [self, o] {
            let d = w.middle - middle;
            let far = [d.y * d.y + d.z * d.z, d.x * d.x + d.z * d.z, d.x * d.x + d.y * d.y, -d.x * d.y, -d.y * d.z, -d.z * d.x];
            for ((a, w_), f) in about.iter_mut().zip(w.about).zip(far) { *a += w_ + w.grams * f; }
        }
        Self { grams, middle, about }
    }
    /// The same thing standing somewhere else.
    pub fn moved(&self, p: &Place) -> Self {
        let axes = [p.dir(Vec3::X), p.dir(Vec3::Y), p.dir(Vec3::Z)];
        let back = |v: Vec3| Vec3::new(axes[0].dot(v), axes[1].dot(v), axes[2].dot(v));
        let row = |v: Vec3| p.dir(self.turned(back(v)));
        let (x, y, z) = (row(Vec3::X), row(Vec3::Y), row(Vec3::Z));
        Self { grams: self.grams, middle: p.point(self.middle), about: [x.x, y.y, z.z, x.y, y.z, z.x] }
    }
    /// The spin that a turn about the middle has: the masses times `w`.
    pub fn turned(&self, w: Vec3) -> Vec3 {
        let [xx, yy, zz, xy, yz, zx] = self.about;
        Vec3::new(xx * w.x + xy * w.y + zx * w.z, xy * w.x + yy * w.y + yz * w.z, zx * w.x + yz * w.y + zz * w.z)
    }
}

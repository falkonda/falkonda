//! A part cut across an axis, as seen along it.
use app_stage::{Cut, Mesh};
use kern_math::{Point3, Transform, Vec2, Vec3};

/// The bodies of a part, each where it stands in the world.
#[derive(Clone, Copy)]
pub struct Body<'a> { pub mesh: &'a Mesh, pub at: Transform }

/// An axis that is looked along, with a direction from which angles count.
#[derive(Clone, Copy, Debug)]
pub struct View { pub o: Point3, pub x: Vec3, pub y: Vec3, pub z: Vec3 }

/// A closed line in a cut, material to its left.
#[derive(Clone, Debug)]
pub struct Line { pub pts: Vec<Vec2>, /** More than nothing around material, less around a hole. */ pub area: f64 }

/// How many rays go out from an axis.
pub const RAYS: usize = 7200;
/// How far the material reaches from the axis along each ray, all around.
#[derive(Clone, Debug)]
pub struct Round { pub out: Vec<f64>, /** Where the material begins, seen from the axis. */ pub inn: Vec<f64>, /** The axis itself goes through nothing. */ pub hollow: bool }

impl View {
    pub fn new(o: Point3, z: Vec3, x: Vec3) -> Option<Self> {
        let z = z.normalized()?;
        let x = (x - z * x.dot(z)).normalized().or_else(|| z.any_perp())?;
        Some(Self { o, x, y: z.cross(x), z })
    }
    pub fn flat(&self, p: Point3) -> Vec2 { let d = p - self.o; Vec2::new(d.dot(self.x), d.dot(self.y)) }
    pub fn high(&self, p: Point3) -> f64 { (p - self.o).dot(self.z) }

    /// The lines around the material at a height.
    pub fn cut(&self, part: &[Body], h: f64) -> Vec<Line> {
        let d = h + self.o.dot(self.z);
        part.iter().flat_map(|b| {
            let back = b.at.inverse();
            let n = back.direction(self.z);
            let c = Cut { n, d: d - self.z.dot(b.at.point(Vec3::ZERO)) };
            b.mesh.slice(c).into_iter().filter(|r| !r.open).map(move |r| Line { area: r.area(c), pts: r.pts.iter().map(|p| self.flat(b.at.point(*p))).collect() })
        }).collect()
    }
    /// From where to where a part reaches along the axis.
    pub fn span(&self, part: &[Body]) -> Option<(f64, f64)> {
        let mut s = (f64::INFINITY, f64::NEG_INFINITY);
        for b in part {
            // measured in the frame of the body, where its corners are
            let (z, o) = (b.at.inverse().direction(self.z), (b.at.point(Vec3::ZERO) - self.o).dot(self.z));
            for c in &b.mesh.v { let h = f64::from(c[0]) * z.x + f64::from(c[1]) * z.y + f64::from(c[2]) * z.z + o; s = (s.0.min(h), s.1.max(h)); }
        }
        (s.0 < s.1).then_some(s)
    }
    pub fn round(lines: &[Line]) -> Option<Round> {
        let (mut out, mut inn, mut n) = (vec![f64::NEG_INFINITY; RAYS], vec![f64::INFINITY; RAYS], vec![0u32; RAYS]);
        let k = RAYS as f64 / std::f64::consts::TAU;
        for l in lines {
            for i in 0..l.pts.len() {
                let (a, b) = (l.pts[i], l.pts[(i + 1) % l.pts.len()]);
                let w = a.cross(b);
                if w == 0.0 { continue; }
                // always gone through ahead, half open, so that a corner counts once
                let (a, b, w) = if w > 0.0 { (a, b, w) } else { (b, a, -w) };
                let from = a.y.atan2(a.x) * k;
                let to = from + w.atan2(a.dot(b)) * k;
                let mut r = from.ceil();
                while r < to {
                    let (s, c) = (r / k).sin_cos();
                    let d = b - a;
                    let far = w / (c * d.y - s * d.x);
                    let i = (r as i64).rem_euclid(RAYS as i64) as usize;
                    if far.is_finite() && far >= 0.0 { (out[i], inn[i], n[i]) = (out[i].max(far), inn[i].min(far), n[i] + 1); }
                    r += 1.0;
                }
            }
        }
        if n.iter().all(|n| *n == 0) { return None; }
        let odd = n.iter().filter(|n| **n % 2 == 1).count();
        Some(Round { out, inn, hollow: odd * 2 < RAYS })
    }
}

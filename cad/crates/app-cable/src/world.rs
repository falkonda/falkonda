//! What stands around a cable: the bodies of the parts, each in the group that moves with it.
use app_stage::touch::Skin;
use kern_math::{Aabb3, Point3, Transform, Vec3};

/// A body that a cable has to keep clear of.
#[derive(Clone, Debug)]
pub struct Body { /** What it moves with. */ pub group: usize, /** Where it is in that. */ pub at: Transform, pub skin: Skin, /** It has no inside. */ pub sheet: bool, /** For whoever asks what was hit. */ pub tag: usize }

#[derive(Clone, Debug, Default)]
pub struct World { pub bodies: Vec<Body> }

/// The bodies in one position of the parts.
pub struct Stand<'a> { world: &'a World, near: Vec<Near> }
struct Near { body: usize, to: Transform, back: Transform, size: Aabb3 }

/// Something near a place: how far, below zero inside of it, and the way out.
#[derive(Clone, Copy, Debug)]
pub struct Wall { pub d: f64, pub n: Vec3, pub body: usize, pub face: u32 }

pub fn boxed(b: Aabb3, t: &Transform) -> Aabb3 { if b.is_empty() { b } else { Aabb3::from_points(app_stage::corners(b).map(|p| t.point(p))) } }

impl World {
    /// The same for many positions at once: whatever stands there at one of them is there.
    pub fn stand_all(&self, spots: &[Vec<Transform>], region: Aabb3) -> Stand<'_> {
        let mut near: Vec<Near> = vec![];
        for s in spots {
            for q in self.stand(s, region).near {
                let far = |t: &Transform| app_stage::corners(q.size).map(|p| t.point(p).dist(q.to.point(p))).fold(0.0, f64::max);
                if !near.iter().any(|n| n.body == q.body && far(&n.to) < 0.02) { near.push(q); }
            }
        }
        Stand { world: self, near }
    }
    /// Only bodies that come near `region` count.
    pub fn stand(&self, groups: &[Transform], region: Aabb3) -> Stand<'_> {
        let near = self.bodies.iter().enumerate().filter_map(|(i, b)| {
            let to = b.at.then(groups.get(b.group)?);
            let size = b.skin.bounds();
            (!size.is_empty() && boxed(size, &to).intersects(&region)).then(|| Near { body: i, to, back: to.inverse(), size })
        }).collect();
        Stand { world: self, near }
    }
}

impl Stand<'_> {
    pub fn is_empty(&self) -> bool { self.near.is_empty() }
    /// Everything nearer to `p` than `most`.
    pub fn walls(&self, p: Point3, most: f64, out: &mut Vec<Wall>) {
        let mut found = vec![];
        for q in &self.near {
            let l = q.back.point(p);
            let (lo, hi) = (q.size.min - l, l - q.size.max);
            if Vec3::new(lo.x.max(hi.x).max(0.0), lo.y.max(hi.y).max(0.0), lo.z.max(hi.z).max(0.0)).norm() > most { continue; }
            let b = &self.world.bodies[q.body];
            found.clear();
            b.skin.walls(l, most, b.sheet, &mut found);
            out.extend(found.iter().map(|(d, n, face)| Wall { d: *d, n: q.to.direction(*n), body: q.body, face: *face }));
        }
    }
    /// The nearest thing, not farther than `most`.
    pub fn nearest(&self, p: Point3, most: f64) -> Option<Wall> { let mut v = vec![]; self.walls(p, most, &mut v); v.into_iter().min_by(|a, b| a.d.total_cmp(&b.d)) }
    /// Whether the straight way from one place to another goes through a surface, each seen from the parts: `from` is where the place was when the
    /// parts stood as in `was`.
    pub fn crossed(&self, was: &Stand, from: Point3, to: Point3) -> bool {
        self.near.iter().any(|q| {
            let Some(w) = was.near.iter().find(|w| w.body == q.body) else { return false };
            let (a, b) = (w.back.point(from), q.back.point(to));
            let (lo, hi) = (a.min(b), a.max(b));
            if !(Aabb3 { min: lo, max: hi }).intersects(&q.size) { return false; }
            let len = a.dist(b);
            let Some(d) = (b - a).normalized() else { return false };
            self.world.bodies[q.body].skin.mesh.ray(app_stage::mesh::Ray { o: a, d }, None).is_some_and(|h| h.t < len)
        })
    }
}

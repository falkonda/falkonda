//! What several tests need. The check of an assembly in here is written on its own: it takes only places, connectors and numbers, and
//! shares no arithmetic with the solver.
#![allow(dead_code)]

pub mod made;

use app_joint::{Assembly, CompId, Connector, Joint, Kind, Place, Unit, Vec3};

/// Numbers that look like chance but are the same each time.
pub struct Rnd(pub u64);
impl Rnd {
    pub fn next(&mut self) -> f64 { self.0 = self.0 * 16807 % 2_147_483_647; self.0 as f64 / 2_147_483_647.0 }
    pub fn between(&mut self, a: f64, b: f64) -> f64 { a + self.next() * (b - a) }
    pub fn below(&mut self, n: usize) -> usize { ((self.next() * n as f64) as usize).min(n - 1) }
    pub fn pick<T: Copy>(&mut self, l: &[T]) -> T { l[self.below(l.len())] }
    pub fn vec(&mut self, r: f64) -> Vec3 { Vec3::new(self.between(-r, r), self.between(-r, r), self.between(-r, r)) }
    pub fn place(&mut self, r: f64) -> Place { let (axis, turn, at) = (self.vec(1.0), self.between(-180.0, 180.0), self.vec(r)); Place { at, ..Place::turned(Vec3::ZERO, axis, turn).unwrap_or(Place::HOME) } }
}

#[track_caller]
pub fn near(a: f64, b: f64, e: f64, what: &str) { assert!((a - b).abs() <= e, "{what}: {a} is not {b} ({:e} off)", (a - b).abs()); }
#[track_caller]
pub fn close(a: Vec3, b: Vec3, e: f64, what: &str) { assert!((a.x - b.x).abs() <= e && (a.y - b.y).abs() <= e && (a.z - b.z).abs() <= e, "{what}: {a:?} is not {b:?}"); }

// ---- arithmetic of its own: rows of numbers, nothing clever ----

pub type M = [[f64; 4]; 4];
pub fn times(a: &M, b: &M) -> M { let mut o = [[0.0; 4]; 4]; for i in 0..4 { for j in 0..4 { for k in 0..4 { o[i][j] += a[i][k] * b[k][j]; } } } o }
pub fn back(m: &M) -> M {
    let mut o = [[0.0; 4]; 4];
    for i in 0..3 { for j in 0..3 { o[i][j] = m[j][i]; } }
    for i in 0..3 { o[i][3] = -(0..3).map(|k| m[k][i] * m[k][3]).sum::<f64>(); }
    o[3][3] = 1.0;
    o
}
pub fn of(p: &Place) -> M {
    let [w, x, y, z] = p.turn;
    [
        [w * w + x * x - y * y - z * z, 2.0 * (x * y - w * z), 2.0 * (x * z + w * y), p.at.x],
        [2.0 * (x * y + w * z), w * w - x * x + y * y - z * z, 2.0 * (y * z - w * x), p.at.y],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), w * w - x * x - y * y + z * z, p.at.z],
        [0.0, 0.0, 0.0, 1.0],
    ]
}
pub fn shift(x: f64, y: f64, z: f64) -> M { [[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z], [0.0, 0.0, 0.0, 1.0]] }
pub fn about(axis: usize, degrees: f64) -> M {
    let (s, c) = degrees.to_radians().sin_cos();
    let mut m = shift(0.0, 0.0, 0.0);
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    (m[a][a], m[a][b], m[b][a], m[b][b]) = (c, -s, s, c);
    m
}
pub fn seen(c: &Connector) -> M {
    let l = c.z.norm();
    let z = [c.z.x / l, c.z.y / l, c.z.z / l];
    let d = c.x.x * z[0] + c.x.y * z[1] + c.x.z * z[2];
    let x = [c.x.x - d * z[0], c.x.y - d * z[1], c.x.z - d * z[2]];
    let l = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
    let x = x.map(|v| v / l);
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    [[x[0], y[0], z[0], c.at.x], [x[1], y[1], z[1], c.at.y], [x[2], y[2], z[2], c.at.z], [0.0, 0.0, 0.0, 1.0]]
}
/// Holder in holder, up to the top.
pub fn world(a: &Assembly, id: CompId) -> M {
    let (mut m, mut at) = (shift(0.0, 0.0, 0.0), a.component(id));
    while let Some(c) = at { m = times(&of(&c.place), &m); at = c.holder.and_then(|h| a.component(h)); }
    m
}

/// How far one joint is off, in mm and in degrees: where its numbers put the second connector, against where that one is.
pub fn gap(a: &Assembly, j: &Joint) -> (f64, f64) {
    let v: Vec<f64> = j.values().iter().map(|v| v.now).collect();
    let want = across(&times(&world(a, j.a.on), &seen(&j.a)), &j.kind, &v, j.offset, j.start, j.flip);
    let is = times(&world(a, j.b.on), &seen(&j.b));
    let d = times(&back(&want), &is);
    let mm = (d[0][3] * d[0][3] + d[1][3] * d[1][3] + d[2][3] * d[2][3]).sqrt();
    let s = ((d[2][1] - d[1][2]).powi(2) + (d[0][2] - d[2][0]).powi(2) + (d[1][0] - d[0][1]).powi(2)).sqrt();
    (mm, s.atan2(d[0][0] + d[1][1] + d[2][2] - 1.0).to_degrees())
}
/// Where a joint puts its second connector, from where the first one is.
pub fn across(from: &M, kind: &Kind, v: &[f64], offset: f64, start: f64, flip: bool) -> M {
    let mut want = *from;
    let mut go = |m: M| want = times(&want, &m);
    go(shift(0.0, 0.0, offset));
    match *kind {
        Kind::Rigid => (),
        Kind::Turning => go(about(2, v[0])),
        Kind::Sliding => go(shift(0.0, 0.0, v[0])),
        Kind::Cylinder => { go(shift(0.0, 0.0, v[0])); go(about(2, v[1])); }
        Kind::Flat => { go(shift(v[0], v[1], 0.0)); go(about(2, v[2])); }
        Kind::Ball => { go(about(0, v[0])); go(about(1, v[1])); go(about(2, v[2])); }
        Kind::Screw { pitch } => { go(about(2, v[0])); go(shift(0.0, 0.0, pitch * v[0] / 360.0)); }
        Kind::Slot => { go(shift(v[0], 0.0, 0.0)); go(about(2, v[1])); }
    }
    go(about(2, start));
    if flip { go(about(0, 180.0)); }
    want
}
/// A connector on `on` that is at `m` in the world now.
pub fn put(a: &Assembly, on: CompId, m: &M) -> Connector {
    let l = times(&back(&world(a, on)), m);
    let col = |k: usize| Vec3::new(l[0][k], l[1][k], l[2][k]);
    Connector::new(on, col(3), col(2), col(0))
}

/// Every joint that is on holds, no limit is passed, driven numbers are where they should be and links are kept.
#[track_caller]
pub fn holds(a: &Assembly, mm: f64, degrees: f64, what: &str) {
    for c in a.components() { assert!(c.place.at.is_finite() && c.place.turn.iter().all(|v| v.is_finite()), "{what}: {} is nowhere", c.name); near(c.place.turn.iter().map(|v| v * v).sum(), 1.0, 1e-12, what); }
    for j in a.joints().iter().filter(|j| j.on) {
        let (g, t) = gap(a, j);
        assert!(g <= mm && t <= degrees, "{what}: {} {:?} is {g:e} mm and {t:e}° off", a.joint_name(j.id).english(), j.kind);
        for (v, (u, _)) in j.values().iter().zip(j.kind.values()) {
            let e = match u { Unit::Mm => mm, Unit::Degrees => degrees };
            assert!(v.lo.is_none_or(|lo| v.now >= lo - e) && v.hi.is_none_or(|hi| v.now <= hi + e), "{what}: {} is past its limit: {v:?}", a.joint_name(j.id).english());
            if let Some(d) = v.drive { near(v.now, d, e, what); }
        }
    }
    for l in a.links().iter().filter(|l| l.on) {
        let at = |v: app_joint::Val| a.joint(v.joint).filter(|j| j.on).map(|j| j.values()[v.k as usize].now);
        let rest: Option<f64> = l.with.iter().map(|(v, r)| at(*v).map(|x| x * r)).sum();
        let (Some(f), Some(t), Some(rest)) = (at(l.from), at(l.to), rest) else { continue };
        // a cam is looked up between the two nearest values of its table, through the four around it
        let (made, e) = match &l.how {
            app_joint::How::Cam(law) => {
                let (n, x) = (law.values().len(), f.rem_euclid(360.0) / 360.0 * law.values().len() as f64);
                let p = |k: usize| law.values()[(x as usize + n + k - 1) % n];
                let u = x.fract();
                (p(0) * -u * (u - 1.0) * (u - 2.0) / 6.0 + p(1) * (u + 1.0) * (u - 1.0) * (u - 2.0) / 2.0 - p(2) * (u + 1.0) * u * (u - 2.0) / 2.0 + p(3) * (u + 1.0) * u * (u - 1.0) / 6.0, 1e-5)
            }
            _ => (l.ratio * f, 1e-7),
        };
        near(t, made + rest + l.offset, e * (1.0 + t.abs()), what);
    }
}

// ---- short ways to say things ----

pub const Z: Vec3 = Vec3::Z;
pub const X: Vec3 = Vec3::X;
pub const Y: Vec3 = Vec3::Y;
pub fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
/// A connector with its axis along z and its x axis along x.
pub fn on(c: CompId, x: f64, y: f64, z: f64) -> Connector { Connector::new(c, v(x, y, z), Z, X) }

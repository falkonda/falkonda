//! Parts made in here from formulas, tied by what is read off them, and checked against the formulas and by whether they run into each other.
use app_gear::*;
use app_joint::*;
use app_stage::{Mesh, corner};
use kern_math::Vec2;
use std::f64::consts::{PI, TAU};

const X: Vec3 = Vec3::X;
const Y: Vec3 = Vec3::Y;
const Z: Vec3 = Vec3::Z;
fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
#[track_caller]
fn near(a: f64, b: f64, e: f64, what: &str) { assert!((a - b).abs() <= e, "{what}: {a} is not {b}"); }

// ---- shapes ----

/// An outline drawn up from one height to another, turned and shrunk on the way.
struct Up { from: f64, to: f64, twist: f64, end: f64, layers: usize }
fn solid(out: &[Vec2], holes: &[Vec<Vec2>], u: Up) -> Mesh {
    let (mut vs, mut tri) = (vec![], vec![]);
    let at = |p: Vec2, i: usize| { let t = i as f64 / u.layers as f64; let (h, k, a) = (u.from + (u.to - u.from) * t, 1.0 + (u.end - 1.0) * t, (u.twist * (u.to - u.from) * t).to_radians()); let (s, c) = a.sin_cos(); v(k * (p.x * c - p.y * s), k * (p.x * s + p.y * c), h) };
    let mut put = |t: [Vec3; 3], f: u32| { let n = (t[1] - t[0]).cross(t[2] - t[0]).normalized().unwrap_or(Z); let k = vs.len() as u32; vs.extend(t.map(|p| corner(p, n, f))); tri.push([k, k + 1, k + 2]); };
    for t in app_stage::fill::triangles(out, holes) { put([at(t[0], 0), at(t[2], 0), at(t[1], 0)], 0); put(t.map(|p| at(p, u.layers)), 1); }
    for l in std::iter::once(out).chain(holes.iter().map(|h| &h[..])) {
        let area: f64 = (0..l.len()).map(|i| l[i].cross(l[(i + 1) % l.len()])).sum();
        let hole = !std::ptr::eq(l.as_ptr(), out.as_ptr());
        for i in 0..l.len() { let (a, b) = (l[i], l[(i + 1) % l.len()]); let (a, b) = if (area > 0.0) != hole { (a, b) } else { (b, a) }; for k in 0..u.layers { put([at(a, k), at(b, k), at(b, k + 1)], 2); put([at(a, k), at(b, k + 1), at(a, k + 1)], 2); } }
    }
    Mesh::new(vs, tri, 3, vec![])
}
fn flat(from: f64, to: f64) -> Up { Up { from, to, twist: 0.0, end: 1.0, layers: 1 } }
fn circle(x: f64, y: f64, r: f64, n: usize) -> Vec<Vec2> { (0..n).map(|i| { let a = TAU * i as f64 / n as f64; Vec2::new(x + r * a.cos(), y + r * a.sin()) }).collect() }
/// Involute teeth, the first one in the middle of the x axis. `more`: how much thinner each side is, in mm.
fn gear(m: f64, z: usize, tip: f64, root: f64, more: f64) -> Vec<Vec2> {
    let (rp, press) = (m * z as f64 / 2.0, 20f64.to_radians());
    let rb = rp * press.cos();
    let inv = |r: f64| if r <= rb { 0.0 } else { let a = (rb / r).acos(); a.tan() - a };
    let half = |r: f64| (PI / (2.0 * z as f64) - more / rp + inv(rp) - inv(r)).max(0.0);
    let mut out = vec![];
    for k in 0..z {
        let c = TAU * k as f64 / z as f64;
        let mut side: Vec<Vec2> = (0..=8).map(|i| { let r = root + (tip - root) * f64::from(i) / 8.0; Vec2::new(r, half(r)) }).collect();
        side.dedup_by(|a, b| (a.x - b.x).abs() < 1e-9);
        for p in &side { let a = c - p.y; out.push(Vec2::new(p.x * a.cos(), p.x * a.sin())); }
        for p in side.iter().rev() { let a = c + p.y; out.push(Vec2::new(p.x * a.cos(), p.x * a.sin())); }
    }
    out
}
fn spur(m: f64, z: usize) -> Vec<Vec2> { let r = m * z as f64 / 2.0; gear(m, z, r + m, r - 1.25 * m, 0.03 * m) }
/// The gap in a ring that takes gears inside: its tooth stands on the x axis.
fn ring_gap(m: f64, z: usize) -> Vec<Vec2> { let r = m * z as f64 / 2.0; let (s, c) = (PI / z as f64).sin_cos(); gear(m, z, r + 1.25 * m, r - m, -0.03 * m).into_iter().map(|p| Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c)).collect() }
fn bored(o: Vec<Vec2>, r: f64, h: f64) -> Mesh { solid(&o, &[circle(0.0, 0.0, r, 40)], flat(0.0, h)) }

// ---- putting them together ----

struct Set { a: Assembly, frame: CompId, m: Vec<Option<Mesh>> }
impl Set {
    fn new() -> Self { let mut a = Assembly::new(); let frame = a.part("Frame"); a.set_ground(frame, true).unwrap(); Self { a, frame, m: vec![None] } }
    fn add(&mut self, name: &str, m: Mesh) -> CompId { self.m.push(Some(m)); self.a.part(name) }
    fn axle(&mut self, c: CompId, at: Vec3, z: Vec3, turned: f64) -> JointId {
        // the part stands turned before anything is tied
        let f = Connector::new(self.frame, at, z, z.any_perp().unwrap());
        let j = self.a.add(Kind::Turning.between(f, Connector::new(c, Vec3::ZERO, Z, X))).unwrap().id;
        self.a.go(j, turned).unwrap();
        j
    }
    fn body(&self, c: CompId) -> Vec<Body<'_>> { let i = self.a.components().iter().position(|k| k.id == c).unwrap(); self.m[i].iter().map(|m| Body { mesh: m, at: self.a.world(c).transform() }).collect() }
    fn offers(&self, a: CompId, b: CompId) -> Result<Vec<Offer>, ecad_say::Said> { offers(&self.a, a, b, &self.body(a), &self.body(b)) }
    fn tie(&mut self, a: CompId, b: CompId) -> (LinkId, Offer) {
        let t = std::time::Instant::now();
        let o = self.offers(a, b).unwrap().remove(0);
        println!("{:?} found in {:.0} ms", o.sort, t.elapsed().as_secs_f64() * 1e3);
        let l = self.a.couple(o.couple.clone()).unwrap();
        if o.fit != 0.0 { self.a.edit_link(l, |c| { let was = c.offset; c.offset = was.map(|w| w + o.fit); }).unwrap(); }
        assert!(self.a.follow(l).ok);
        (l, o)
    }
    fn now(&self, j: JointId) -> f64 { self.a.joint(j).unwrap().now() }
    /// How deep two parts reach into each other at one height, looked at through places of one outline in the other one.
    fn deep(&self, a: CompId, b: CompId, z: Vec3, h: f64) -> f64 {
        let w = View::new(Vec3::ZERO, z, z.any_perp().unwrap()).unwrap();
        let (p, q) = (w.cut(&self.body(a), h), w.cut(&self.body(b), h));
        let into = |p: &[app_gear::view::Line], q: &[app_gear::view::Line]| p.iter().flat_map(|l| &l.pts).filter(|x| q.iter().filter(|l| around(&l.pts, **x)).count() % 2 == 1).map(|x| q.iter().flat_map(|l| (0..l.pts.len()).map(move |i| far(*x, l.pts[i], l.pts[(i + 1) % l.pts.len()]))).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max);
        into(&p, &q).max(into(&q, &p))
    }
}
fn around(l: &[Vec2], p: Vec2) -> bool { (0..l.len()).filter(|i| { let (a, b) = (l[*i], l[(i + 1) % l.len()]); (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) }).count() % 2 == 1 }
fn far(p: Vec2, a: Vec2, b: Vec2) -> f64 { let d = b - a; let t = ((p - a).dot(d) / d.norm2()).clamp(0.0, 1.0); p.dist(a + d * t) }

#[test]
fn three_wheels() {
    // every way the axes can point, and wheels that stand anyhow at first
    for (k, z) in [Z, -Z, X, v(0.3, -0.5, 0.7).normalized().unwrap()].into_iter().enumerate() {
        let mut s = Set::new();
        let c = [("Small", 12), ("Middle", 30), ("Large", 45)].map(|(n, t)| s.add(n, bored(spur(2.0, t), 4.0, 8.0)));
        let x = z.any_perp().unwrap();
        let y = z.cross(x);
        let b = x * 42.0;
        let d = b + (x * 0.6 + y * 0.8) * 75.0;
        // one axle is told from the other side
        let j = [s.axle(c[0], Vec3::ZERO, z, 7.0), s.axle(c[1], b, z, -3.3), s.axle(c[2], if k == 1 { d } else { d + z * 8.0 }, if k == 1 { z } else { -z }, 1.0 + k as f64)];
        let w = if k == 1 { 1.0 } else { -1.0 };
        let (_, o) = s.tie(c[0], c[1]);
        assert_eq!((o.sort, o.sure, &o.couple.how), (Sort::Gears, true, &How::Gears { a: 12.0, b: 30.0, teeth: true, inside: false }), "{}", o.why.english());
        near(o.fit.abs(), 0.0, 6.0, "no more than half a tooth");
        let (_, o) = s.tie(c[1], c[2]);
        assert_eq!(o.couple.how, How::Gears { a: 30.0, b: 45.0, teeth: true, inside: false });
        let was = j.map(|j| s.now(j));
        for d in [0.0, 1.7, 8.0, 100.0, 1000.0, -333.0, 0.0] {
            s.a.drive(j[0], was[0] + d).unwrap();
            near(s.now(j[1]) - was[1], -d * 12.0 / 30.0, 1e-9, "the middle one");
            near(s.now(j[2]) - was[2], w * d * 12.0 / 45.0, 1e-9, "the large one");
            let h = 4.0;
            for (p, q) in [(0, 1), (1, 2)] { let e = s.deep(c[p], c[q], z, h); assert!(e < 0.012, "{k} at {d}: {p} and {q} reach {e} into each other"); }
        }
    }
}

#[test]
fn a_ring_and_a_planet_gearbox() {
    // a ring that turns around a small wheel, both ways of asking
    for turn in [false, true] {
        let mut s = Set::new();
        let small = s.add("Small", bored(spur(1.5, 14), 3.0, 6.0));
        let ring = s.add("Ring", solid(&circle(0.0, 0.0, 42.0, 200), &[ring_gap(1.5, 50)], flat(0.0, 6.0)));
        let (js, jr) = (s.axle(small, v(0.0, 27.0, 0.0), Z, 11.0), s.axle(ring, Vec3::ZERO, Z, 5.0));
        let (_, o) = if turn { s.tie(ring, small) } else { s.tie(small, ring) };
        assert!(o.sure && matches!(o.couple.how, How::Gears { inside: true, teeth: true, a, b } if a.min(b) == 14.0 && a.max(b) == 50.0), "{o:?}");
        let was = (s.now(js), s.now(jr));
        for d in [0.0, 9.0, 77.0, -500.0] { s.a.drive(js, was.0 + d).unwrap(); near(s.now(jr) - was.1, d * 14.0 / 50.0, 1e-9, "the same way round"); let e = s.deep(small, ring, Z, 3.0); assert!(e < 0.012, "{turn} {d}: {e}"); }
    }
    // sun 20, planets 16, ring 52: three planets on an arm. 1 + 52/20 = 3.6
    let mut s = Set::new();
    let sun = s.add("Sun", bored(spur(1.0, 20), 3.0, 6.0));
    let ring = s.add("Ring", solid(&circle(0.0, 0.0, 30.0, 200), &[ring_gap(1.0, 52)], flat(0.0, 6.0)));
    s.a.tie(Kind::Rigid.between(Connector::new(s.frame, Vec3::ZERO, Z, X), Connector::new(ring, Vec3::ZERO, Z, X))).unwrap();
    let arm = s.add("Arm", solid(&circle(0.0, 0.0, 20.0, 60), &[], flat(-3.0, -1.0)));
    let (js, ja) = (s.axle(sun, Vec3::ZERO, Z, 2.0), s.axle(arm, Vec3::ZERO, Z, 0.0));
    let planets: Vec<(CompId, JointId)> = (0..3).map(|i| {
        let p = s.add("Planet", bored(spur(1.0, 16), 2.0, 6.0));
        let (y, x) = (TAU * f64::from(i) / 3.0).sin_cos();
        (p, s.a.add(Kind::Turning.between(Connector::new(arm, v(18.0 * x, 18.0 * y, 0.0), Z, X), Connector::new(p, Vec3::ZERO, Z, X))).unwrap().id)
    }).collect();
    for (p, _) in &planets { let (_, o) = s.tie(sun, *p); assert!(o.sure && o.couple.with.len() == 1, "{o:?}"); let (_, o) = s.tie(ring, *p); assert!(matches!(o.couple.how, How::Gears { a: 52.0, b: 16.0, inside: true, teeth: true }), "{o:?}"); }
    assert_eq!(s.a.state().free, 1);
    let was = (s.now(js), s.now(ja), s.now(planets[1].1));
    for d in [36.0, 3600.0, -100.0] {
        s.a.drive(js, was.0 + d).unwrap();
        near(s.now(ja) - was.1, d / 3.6, 1e-7, "the arm");
        near(s.now(planets[1].1) - was.2, -d / 3.6 * 52.0 / 16.0, 1e-7, "a planet");
        for (p, _) in &planets { let e = s.deep(sun, *p, Z, 3.0).max(s.deep(ring, *p, Z, 3.0)); assert!(e < 0.012, "at {d}: {e}"); }
    }
}

#[test]
fn belts() {
    let mut s = Set::new();
    // a small wheel with teeth between two discs, and a large one without discs
    let mut small = bored(gear(2.0, 16, 15.5, 14.0, 0.0), 4.0, 10.0);
    let disc = |a: f64, b: f64| solid(&circle(0.0, 0.0, 19.0, 90), &[], flat(a, b));
    for d in [disc(-2.0, 0.0), disc(10.0, 12.0)] { let k = small.v.len() as u32; let (mut vs, mut tri) = (small.v.clone(), small.tri.clone()); vs.extend(&d.v); tri.extend(d.tri.iter().map(|t| t.map(|i| i + k))); small = Mesh::new(vs, tri, 3, vec![]); }
    let a = s.add("Small", small);
    let b = s.add("Large", bored(gear(2.0, 48, 47.5, 46.0, 0.0), 6.0, 9.0));
    let c = s.add("Smooth", bored(circle(0.0, 0.0, 25.0, 100), 6.0, 9.0));
    let d = s.add("Other", bored(circle(0.0, 0.0, 50.0, 200), 6.0, 9.0));
    let j = [s.axle(a, Vec3::ZERO, Z, 0.0), s.axle(b, v(150.0, 0.0, 0.5), Z, 0.0), s.axle(c, v(0.0, 200.0, 0.0), -Z, 0.0), s.axle(d, v(150.0, 200.0, 0.0), Z, 0.0)];
    let (_, o) = s.tie(a, b);
    assert_eq!((o.sort, o.sure, o.couple.how), (Sort::Belt, true, How::Belt { a: 16.0, b: 48.0, teeth: true, crossed: false }));
    let (_, o) = s.tie(c, d);
    assert!(o.sort == Sort::Belt && matches!(o.couple.how, How::Belt { a, b, teeth: false, .. } if (a - 50.0).abs() < 1e-3 && (b - 100.0).abs() < 1e-3), "{o:?}");
    for d in [90.0, -4000.0] { s.a.drive(j[0], d).unwrap(); near(s.now(j[1]), d / 3.0, 1e-9, "the same way"); s.a.drive(j[2], d).unwrap(); near(s.now(j[3]), -d / 2.0, 1e-3, "against its own axis"); }
    // smooth wheels that touch are gears that were drawn without teeth
    let mut s = Set::new();
    let (a, b) = (s.add("A", bored(circle(0.0, 0.0, 10.0, 90), 2.0, 5.0)), s.add("B", bored(circle(0.0, 0.0, 30.0, 180), 2.0, 5.0)));
    s.axle(a, Vec3::ZERO, Z, 0.0);
    s.axle(b, v(40.0, 0.0, 0.0), Z, 0.0);
    let o = &s.offers(a, b).unwrap()[0];
    assert!(o.sort == Sort::Gears && o.sure && matches!(o.couple.how, How::Gears { teeth: false, .. }) && (o.couple.ratio + 1.0 / 3.0).abs() < 1e-4, "{o:?}");
}

#[test]
fn racks_and_spindles() {
    for (k, side) in [1.0, -1.0].into_iter().enumerate() { for back in [false, true] {
        let mut s = Set::new();
        let m = 1.5;
        let w = s.add("Pinion", bored(spur(m, 18), 3.0, 6.0));
        let p = PI * m;
        // teeth up, the tips at +m over the line that rolls
        let (up, down, half) = (m, -1.25 * m, |y: f64| p / 4.0 - y * 20f64.to_radians().tan() - 0.03 * m);
        let mut o = vec![Vec2::new(-1.0, -8.0), Vec2::new(30.0 * p + 1.0, -8.0), Vec2::new(30.0 * p + 1.0, down)];
        for i in (0..30).rev() { let c = (i as f64 + 0.5) * p; for (y, s) in [(down, 1.0), (up, 1.0), (up, -1.0), (down, -1.0)] { o.push(Vec2::new(c + s * half(y), y)); } }
        o.push(Vec2::new(-1.0, down));
        let r = s.add("Rack", solid(&o, &[], flat(0.0, 5.0)));
        let jw = s.axle(w, Vec3::ZERO, Z, 13.0);
        // under the wheel, or over it and turned over
        let on = |c, back: bool| Connector::new(c, Vec3::ZERO, if back { -X } else { X }, Z);
        let f = if side > 0.0 { v(-50.0, -13.5, 0.0) } else { v(50.0, 13.5, 0.0) };
        let go = if (side > 0.0) != back { X } else { -X };
        let jr = s.a.tie(Kind::Sliding.between(Connector::new(s.frame, f, go, Z), on(r, back)).flip(false).start(0.0)).unwrap();
        assert!(s.a.solve().ok);
        s.a.go(jr, 2.2).unwrap();
        let (_, o) = if back { s.tie(r, w) } else { s.tie(w, r) };
        assert!(o.sort == Sort::Rack && o.sure && matches!(o.couple.how, How::Rack { turn } if (turn - 18.0 * p).abs() < 1e-3), "{o:?}");
        let was = (s.now(jw), s.a.world(r).at.x);
        for d in [0.0, 10.0, 123.0, -200.0] {
            s.a.drive(jw, was.0 + d).unwrap();
            // rolled on the rack under it, the rim goes with it
            near(s.a.world(r).at.x - was.1, side * d / 360.0 * 18.0 * p, 1e-3, "the rack");
            let e = s.deep(w, r, Z, 3.0);
            assert!(e < 0.012, "{k} {back} at {d}: {e}");
        }
    } }
    // a spindle with a right-hand thread of 5 mm and two starts, and a nut that only slides
    let mut s = Set::new();
    let bump: Vec<Vec2> = (0..180).map(|i| { let a = TAU * f64::from(i) / 180.0; let r = 10.0 + (2.0 * a).cos(); Vec2::new(r * a.cos(), r * a.sin()) }).collect();
    let sp = s.add("Spindle", solid(&bump, &[], Up { from: 0.0, to: 60.0, twist: 36.0, end: 1.0, layers: 600 }));
    let nut = s.add("Nut", bored(circle(0.0, 0.0, 20.0, 60), 11.5, 8.0));
    let j = s.axle(sp, Vec3::ZERO, Z, 0.0);
    let n = s.a.tie(Kind::Sliding.between(Connector::new(s.frame, v(0.0, 0.0, 20.0), Z, X), Connector::new(nut, Vec3::ZERO, Z, X))).unwrap();
    let (_, o) = s.tie(sp, nut);
    assert!(o.sort == Sort::Rack && o.sure, "{o:?}");
    let was = s.now(n);
    s.a.drive(j, 360.0).unwrap();
    // one turn is 10 mm, and a right-hand thread that turns ahead pulls its nut down
    near(s.now(n) - was, -10.0, 1e-4, "the nut");
}

#[test]
fn worms_and_cones() {
    // a worm along x under a wheel about y
    for hand in [1.0, -1.0] {
        let mut s = Set::new();
        let bump: Vec<Vec2> = (0..120).map(|i| { let a = TAU * f64::from(i) / 120.0; let r = 8.0 + 1.5 * a.cos(); Vec2::new(r * a.cos(), r * a.sin()) }).collect();
        let lead = PI * 1.5;
        let worm = s.add("Worm", solid(&bump, &[], Up { from: -20.0, to: 20.0, twist: hand * 360.0 / lead, end: 1.0, layers: 400 }));
        let wheel = s.add("Wheel", bored(spur(1.5, 40), 5.0, 8.0));
        let (jo, jw) = (s.axle(worm, Vec3::ZERO, X, 0.0), s.axle(wheel, v(0.0, -4.0, 38.0), Y, 0.0));
        let (_, o) = s.tie(worm, wheel);
        assert!(o.sort == Sort::Gears && o.sure && matches!(o.couple.how, How::Gears { a: 1.0, b: 40.0, .. }), "{o:?}");
        let was = s.now(jw);
        s.a.drive(jo, 360.0).unwrap();
        // the thread moves against the turn by its lead, and takes the lowest place of the wheel along: that goes to -x·ω for a turn about y
        near(s.now(jw) - was, hand * 9.0, 1e-9, "the wheel");
        let o = &s.offers(wheel, worm).unwrap()[0];
        near(o.couple.ratio, hand * 40.0, 1e-9, "asked the other way round");
    }
    // two cones on axes at a right angle, 20 and 40 teeth
    let mut s = Set::new();
    let a = s.add("Small", solid(&spur(2.0, 20), &[], Up { from: -40.0, to: -30.0, twist: 0.0, end: 0.75, layers: 1 }));
    let b = s.add("Large", solid(&spur(2.0, 40), &[], Up { from: -20.0, to: -15.0, twist: 0.0, end: 0.75, layers: 1 }));
    let (ja, jb) = (s.axle(a, Vec3::ZERO, -X, 0.0), s.axle(b, Vec3::ZERO, Z, 0.0));
    let (_, o) = s.tie(a, b);
    assert!(o.sort == Sort::Gears && o.sure && matches!(o.couple.how, How::Gears { a: 20.0, b: 40.0, .. }), "{o:?}");
    let was = s.now(jb);
    s.a.drive(ja, 90.0).unwrap();
    // they touch at (40, 0, -20). There the small one, about -x, goes to -y·(-20)... = -x × (40,0,-20) = (0,-20,0); the large one: z × = (0,40,0)
    near(s.now(jb) - was, -45.0, 1e-9, "cones");
}

/// The cam as a formula: a round disc beside its axle, under a roller or a flat plate.
#[test]
fn cams() {
    let (e, r, q) = (5.0, 20.0, 4.0);
    for (kind, first) in [("roller", 0.0), ("roller", 130.0), ("plate", 40.0), ("own pin", -70.0)] { for flip in [false, true] {
        let mut s = Set::new();
        let disc = s.add("Cam", solid(&circle(e, 0.0, r, 120), &[circle(0.0, 0.0, 3.0, 30)], flat(0.0, 6.0)));
        let rod = s.add("Rod", if kind == "plate" { solid(&[Vec2::new(-30.0, 0.0), Vec2::new(30.0, 0.0), Vec2::new(30.0, 5.0), Vec2::new(-30.0, 5.0)], &[], flat(0.0, 6.0)) } else { solid(&circle(0.0, 0.0, q, 90), &[], flat(-1.0, 7.0)) });
        let j = s.axle(disc, Vec3::ZERO, Z, first);
        let x = Z.any_perp().unwrap();
        let on = |c, at| Connector::new(c, at, if flip { -Y } else { Y }, X);
        let k = s.a.add(Kind::Sliding.between(on(s.frame, v(0.0, 60.0, 0.0)), on(rod, Vec3::ZERO))).unwrap().id;
        let mut pick = rod;
        if kind == "own pin" { pick = s.add("Roller", solid(&circle(0.0, 0.0, q, 90), &[], flat(-1.0, 7.0))); s.a.add(Kind::Turning.between(Connector::new(rod, Vec3::ZERO, Z, X), Connector::new(pick, Vec3::ZERO, Z, X))).unwrap(); }
        let (_, o) = s.tie(disc, pick);
        assert!(o.sort == Sort::Cam && o.sure, "{kind}: {o:?}");
        assert_eq!(o.couple.to, k.val(0));
        let mut worst = 0.0f64;
        for i in 0..200 {
            let d = f64::from(i) * 7.3 - 500.0;
            s.a.drive(j, d).unwrap();
            // where the middle of the disc is
            let c = s.a.world(disc).point(v(e, 0.0, 0.0));
            let want = if kind == "plate" { c.y + r } else { c.y + ((r + q).powi(2) - c.x * c.x).sqrt() };
            worst = worst.max((s.a.world(rod).at.y - want).abs());
        }
        println!("{kind} {flip}: {worst:.6} mm off at most (x {x:?})");
        assert!(worst < 5e-4, "{kind}: {worst}");
        // how evenly it goes: what counts in a simulation
        if let How::Cam(l) = &s.a.links()[0].how { let bend = (0..3600).map(|i| l.look(f64::from(i) / 10.0).2.abs()).fold(0.0, f64::max) * (180.0 / PI).powi(2); println!("   bends by {bend:.3} mm/rad² at most"); assert!(bend < 8.0, "{kind} trembles: {bend}"); }
    } }
}

#[test]
fn a_cam_that_swings_an_arm_and_one_with_a_groove() {
    // an arm on a pin at (50, 0) with a roller at its end, over a disc beside its axle
    let (e, r, q, l) = (6.0, 18.0, 5.0, 50.0);
    for up in [1.0, -1.0] {
        let mut s = Set::new();
        let disc = s.add("Cam", solid(&circle(e, 0.0, r, 120), &[], flat(0.0, 6.0)));
        let arm = s.add("Arm", solid(&circle(-l, 0.0, q, 90), &[], flat(0.0, 6.0)));
        let (j, k) = (s.axle(disc, Vec3::ZERO, Z, 33.0), s.axle(arm, v(50.0, 0.0, 0.0), if up > 0.0 { Z } else { -Z }, 90.0));
        // the arm stands somewhere above or below the cam at first
        let x = s.a.world(arm).point(v(-l, 0.0, 0.0));
        let side = x.y.signum();
        let (_, o) = s.tie(disc, arm);
        assert!(o.sort == Sort::Cam && o.sure, "{o:?}");
        let mut worst = 0.0f64;
        for i in 0..100 {
            s.a.drive(j, f64::from(i) * 11.1).unwrap();
            let (c, p) = (s.a.world(disc).point(v(e, 0.0, 0.0)), s.a.world(arm).point(v(-l, 0.0, 0.0)));
            worst = worst.max((c.dist(p) - r - q).abs());
            assert!(p.y * side > 0.0);
        }
        println!("arm: {worst:.6} mm between roller and cam at most");
        assert!(worst < 1e-3, "{worst}");
        let _ = k;
    }
    // a pin in a groove around the axle: the rod goes both ways, led by the island in the middle
    let mut s = Set::new();
    let mut plate = solid(&circle(0.0, 0.0, 40.0, 180), &[circle(4.0, 0.0, 26.0, 180)], flat(0.0, 5.0));
    let isle = solid(&circle(4.0, 0.0, 20.0, 180), &[], flat(0.0, 5.0));
    let k = plate.v.len() as u32;
    let (mut vs, mut tri) = (plate.v.clone(), plate.tri.clone());
    vs.extend(&isle.v);
    tri.extend(isle.tri.iter().map(|t| t.map(|i| i + k)));
    plate = Mesh::new(vs, tri, 3, vec![]);
    let disc = s.add("Cam", plate);
    let rod = s.add("Rod", solid(&circle(0.0, 0.0, 3.0, 60), &[], flat(1.0, 9.0)));
    let j = s.axle(disc, Vec3::ZERO, Z, 0.0);
    let on = |c, y| Connector::new(c, v(0.0, y, 0.0), Y, X);
    let k = s.a.add(Kind::Sliding.between(on(s.frame, 23.0), on(rod, 0.0))).unwrap().id;
    let (_, o) = s.tie(disc, rod);
    assert!(o.sort == Sort::Cam && o.sure, "{o:?}");
    let _ = k;
    for d in [0.0, 70.0, 190.0, 300.0] { s.a.drive(j, d).unwrap(); let c = s.a.world(disc).point(v(4.0, 0.0, 0.0)); near(s.a.world(rod).at.y, c.y + (23f64.powi(2) - c.x * c.x).sqrt(), 1e-3, "in the groove"); }
}

#[test]
fn what_cannot_be_says_why() {
    let mut s = Set::new();
    let a = s.add("One", bored(spur(2.0, 12), 4.0, 8.0));
    let b = s.add("Two", bored(spur(2.0, 12), 4.0, 8.0));
    let no = |s: &Set, a, b| s.offers(a, b).unwrap_err();
    assert!(no(&s, a, a).contains("same part"));
    assert!(no(&s, a, b).contains("“One” and “Two” are not held"), "{:?}", no(&s, a, b));
    s.axle(a, Vec3::ZERO, Z, 0.0);
    assert!(no(&s, a, b).starts_with("“Two” is not held by any joint yet"));
    s.a.tie(Kind::Rigid.between(Connector::new(a, Vec3::ZERO, Z, X), Connector::new(b, v(0.0, 0.0, 10.0), Z, X))).unwrap();
    assert!(no(&s, a, b).contains("move as one piece"));
    assert!(no(&s, a, s.frame).contains("do not turn or slide"));
}

//! Assemblies that several tests and the speed table use.
#![allow(dead_code)]

use app_joint::*;

const X: Vec3 = Vec3::X;
const Y: Vec3 = Vec3::Y;
const Z: Vec3 = Vec3::Z;
fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
/// A connector with its axis along z and its x axis along x.
fn on(c: CompId, x: f64, y: f64, z: f64) -> Connector { Connector::new(c, v(x, y, z), Z, X) }
fn at(x: f64, y: f64, z: f64, degrees: f64) -> Place { Place { at: v(x, y, z), ..Place::turned(Vec3::ZERO, Z, degrees).unwrap() } }

/// The robot arm of the design: a turntable, a shoulder, an elbow and a wrist. Bends lift with a growing angle.
pub fn arm() -> (Assembly, [CompId; 5], [JointId; 4]) {
    let mut a = Assembly::new();
    let c = ["Base", "Turntable", "Upper arm", "Forearm", "Gripper"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    let bend = |c: CompId, x: f64, z: f64| Connector::new(c, v(x, 0.0, z), -Y, X);
    let j = [
        a.tie(Kind::Turning.between(on(c[0], 0.0, 0.0, 60.0), on(c[1], 0.0, 0.0, 0.0)).name("Turntable").limits(-170.0, 170.0)).unwrap(),
        a.tie(Kind::Turning.between(bend(c[1], 0.0, 35.0), bend(c[2], 0.0, 0.0)).name("Shoulder").limits(-24.0, 204.0)).unwrap(),
        a.tie(Kind::Turning.between(bend(c[2], 150.0, 0.0), bend(c[3], 0.0, 0.0)).name("Elbow").limits(-145.0, 145.0)).unwrap(),
        a.tie(Kind::Turning.between(bend(c[3], 130.0, 0.0), bend(c[4], 0.0, 0.0)).name("Wrist").limits(-101.0, 101.0)).unwrap(),
    ];
    for (j, v) in j.iter().zip([-28.0, 62.0, -84.0, -44.0]) { a.set_drive(*j, Some(v)).unwrap(); a.set_rest(*j, Some(v)).unwrap(); }
    assert!(a.solve().ok);
    for j in j { a.set_drive(j, None).unwrap(); }
    (a, c, j)
}

/// A scissor lift of `n` stages with bars of 100 mm, 30° steep, and the joint at its left foot. It has 2n + 2 components.
pub fn scissor(n: usize) -> (Assembly, CompId, JointId) {
    let mut a = Assembly::new();
    let (w, h) = (100.0 * 30f64.to_radians().cos(), 50.0);
    let base = a.part("Base");
    a.set_ground(base, true).unwrap();
    let mut bars = vec![];
    for i in 0..n {
        let y = h * i as f64;
        let (p, q) = (a.part(format!("Bar {}", 2 * i + 1)), a.part(format!("Bar {}", 2 * i + 2)));
        a.set_world(p, at(0.0, y, 0.0, 30.0)).unwrap();
        a.set_world(q, at(w, y, 0.0, 150.0)).unwrap();
        a.tie(Kind::Turning.between(on(p, 50.0, 0.0, 0.0), on(q, 50.0, 0.0, 0.0))).unwrap();
        bars.push((p, q));
    }
    for s in bars.windows(2) {
        a.tie(Kind::Turning.between(on(s[0].0, 100.0, 0.0, 0.0), on(s[1].1, 0.0, 0.0, 0.0))).unwrap();
        a.tie(Kind::Turning.between(on(s[0].1, 100.0, 0.0, 0.0), on(s[1].0, 0.0, 0.0, 0.0))).unwrap();
    }
    let top = a.part("Platform");
    a.set_world(top, at(0.0, h * n as f64, 0.0, 0.0)).unwrap();
    let foot = a.tie(Kind::Turning.between(on(base, 0.0, 0.0, 0.0), on(bars[0].0, 0.0, 0.0, 0.0)).name("Foot")).unwrap();
    a.tie(Kind::Slot.between(on(base, 0.0, 0.0, 0.0), on(bars[0].1, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(top, 0.0, 0.0, 0.0), on(bars[n - 1].1, 100.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Slot.between(on(top, 0.0, 0.0, 0.0), on(bars[n - 1].0, 100.0, 0.0, 0.0))).unwrap();
    (a, top, foot)
}

/// A platform on six legs that get longer and shorter, each with a ball at both ends. Gives the platform and the legs' slides.
pub fn stewart() -> (Assembly, CompId, Vec<JointId>) {
    let mut a = Assembly::new();
    let base = a.part("Base");
    a.set_ground(base, true).unwrap();
    let top = a.part("Platform");
    a.set_world(top, at(0.0, 0.0, 150.0, 0.0)).unwrap();
    let mut slides = vec![];
    for i in 0..6 {
        let pair = f64::from(i / 2) * 120.0;
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let p = (pair + side * 15.0).to_radians();
        let q = (pair + side * 45.0).to_radians();
        let (p, q) = (v(120.0 * p.cos(), 120.0 * p.sin(), 0.0), v(80.0 * q.cos(), 80.0 * q.sin(), 0.0));
        let up = (q + Z * 150.0 - p).normalized().unwrap();
        let (tube, rod) = (a.part(format!("Tube {}", i + 1)), a.part(format!("Rod {}", i + 1)));
        let f = Place::from_frame(&Frame::new(p, up, X).unwrap());
        a.set_world(tube, f).unwrap();
        a.set_world(rod, Place { at: q + Z * 150.0, ..f }).unwrap();
        a.tie(Kind::Ball.between(on(base, p.x, p.y, 0.0), on(tube, 0.0, 0.0, 0.0))).unwrap();
        slides.push(a.tie(Kind::Sliding.between(on(tube, 0.0, 0.0, 0.0), on(rod, 0.0, 0.0, 0.0)).limits(100.0, 260.0)).unwrap());
        a.tie(Kind::Ball.between(on(top, q.x, q.y, 0.0), on(rod, 0.0, 0.0, 0.0))).unwrap();
    }
    (a, top, slides)
}

/// `n` links of 20 mm in a row, a little bent, the first one on the ground. Axes point up and sideways in turns if `twist`.
pub fn chain(n: usize, twist: bool) -> (Assembly, CompId) {
    let mut a = Assembly::new();
    let mut last = a.part("Anchor");
    a.set_ground(last, true).unwrap();
    for i in 1..n {
        let c = a.part(format!("Link {i}"));
        let z = if twist && i % 2 == 0 { Y } else { Z };
        a.tie(Kind::Turning.between(Connector::new(last, v(if i == 1 { 0.0 } else { 20.0 }, 0.0, 0.0), z, X), Connector::new(c, Vec3::ZERO, z, X)).drive(if i % 7 < 3 { 9.0 } else { -6.0 })).unwrap();
        last = c;
    }
    assert!(a.solve().ok);
    let all: Vec<JointId> = a.joints().iter().map(|j| j.id).collect();
    for j in all { a.set_drive(j, None).unwrap(); }
    (a, last)
}

/// 50 components and 60 joints between the ground and the tip: eleven four-bars one on the other, with single links in between.
pub fn tower() -> (Assembly, CompId) {
    let mut a = Assembly::new();
    let mut last = a.part("Base");
    a.set_ground(last, true).unwrap();
    // where the next thing goes on, seen from `last`
    let mut place = Place::HOME;
    let mut n = 0;
    let mut link = |a: &mut Assembly, last: &mut CompId, place: &mut Place| {
        n += 1;
        let c = a.part(format!("Link {n}"));
        let turn = if n % 3 == 0 { Place::turned(Vec3::ZERO, X, 90.0).unwrap() } else { Place::HOME };
        let world = turn.then(place).then(&a.world(*last));
        a.set_world(c, Place::turned(Vec3::ZERO, Z, 12.0).unwrap().then(&world)).unwrap();
        a.tie(Kind::Turning.between(Connector::from_frame(*last, &turn.then(place).frame().unwrap()), on(c, 0.0, 0.0, 0.0))).unwrap();
        (*last, *place) = (c, Place::shift(25.0, 0.0, 0.0));
    };
    for i in 0..11 {
        // a base line of 40, sides of 50, and 30 on top
        let world = place.then(&a.world(last));
        let base = |x: f64| Connector::from_frame(last, &Place::shift(x, 0.0, 0.0).then(&place).frame().unwrap());
        let [l, r, t] = ["Left", "Right", "Top"].map(|s| a.part(format!("{s} {}", i + 1)));
        let up = (50f64.powi(2) - 25.0).sqrt();
        let lean = (up / 50.0).asin().to_degrees();
        a.set_world(l, at(0.0, 0.0, 0.0, lean).then(&world)).unwrap();
        a.set_world(r, at(40.0, 0.0, 0.0, 180.0 - lean).then(&world)).unwrap();
        a.set_world(t, at(5.0, up, 0.0, 0.0).then(&world)).unwrap();
        a.tie(Kind::Turning.between(base(0.0), on(l, 0.0, 0.0, 0.0))).unwrap();
        a.tie(Kind::Turning.between(base(40.0), on(r, 0.0, 0.0, 0.0))).unwrap();
        a.tie(Kind::Turning.between(on(l, 50.0, 0.0, 0.0), on(t, 0.0, 0.0, 0.0))).unwrap();
        a.tie(Kind::Turning.between(on(r, 50.0, 0.0, 0.0), on(t, 30.0, 0.0, 0.0))).unwrap();
        (last, place) = (t, Place::shift(15.0, 5.0, 0.0));
        link(&mut a, &mut last, &mut place);
        if i % 2 == 0 && i < 10 { link(&mut a, &mut last, &mut place); }
    }
    assert_eq!((a.components().len(), a.joints().len()), (50, 60));
    (a, last)
}

/// `w` times `h` plates of 20 mm that hang together at their corners, every second one turned the other way: as one of them turns, all do.
pub fn squares(w: usize, h: usize) -> (Assembly, Vec<CompId>) {
    let mut a = Assembly::new();
    let t = 20f64;
    // between two middles: half a diagonal of each, folded by the angle
    let d = 20.0 * 2f64.sqrt();
    let step = d * t.to_radians().cos();
    let mut all = vec![];
    for y in 0..h { for x in 0..w {
        let c = a.part(format!("Plate {}", all.len() + 1));
        a.set_world(c, at(step * x as f64, step * y as f64, 0.0, if (x + y) % 2 == 0 { t } else { -t })).unwrap();
        all.push(c);
    } }
    a.set_ground(all[0], true).unwrap();
    let r = d / 2.0;
    for y in 0..h { for x in 0..w {
        let c = all[y * w + x];
        if x + 1 < w { a.tie(Kind::Turning.between(on(c, r, 0.0, 0.0), on(all[y * w + x + 1], -r, 0.0, 0.0))).unwrap(); }
        if y + 1 < h { a.tie(Kind::Turning.between(on(c, 0.0, r, 0.0), on(all[(y + 1) * w + x], 0.0, -r, 0.0))).unwrap(); }
    } }
    (a, all)
}

/// `w` times `h` crosses of 20 mm joined by balls at their ends, like a net. One corner stands on the ground.
pub fn net(w: usize, h: usize) -> (Assembly, Vec<CompId>) {
    let mut a = Assembly::new();
    let mut all = vec![];
    for y in 0..h { for x in 0..w {
        let c = a.part(format!("Cross {}", all.len() + 1));
        a.set_world(c, at(20.0 * x as f64, 20.0 * y as f64, 0.0, 0.0)).unwrap();
        all.push(c);
    } }
    a.set_ground(all[0], true).unwrap();
    for y in 0..h { for x in 0..w {
        let c = all[y * w + x];
        if x + 1 < w { a.tie(Kind::Ball.between(on(c, 10.0, 0.0, 0.0), on(all[y * w + x + 1], -10.0, 0.0, 0.0))).unwrap(); }
        if y + 1 < h { a.tie(Kind::Ball.between(on(c, 0.0, 10.0, 0.0), on(all[(y + 1) * w + x], 0.0, -10.0, 0.0))).unwrap(); }
    } }
    (a, all)
}

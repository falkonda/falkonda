//! Mechanics against what is known by heart.

use app_joint::*;
use app_run::*;

const DOWN: Vec3 = Vec3::new(0.0, 0.0, -1.0);

#[track_caller]
fn near(a: f64, b: f64, part: f64, what: &str) { assert!((a - b).abs() <= part * b.abs().max(1e-12), "{what}: {a} is not {b}"); }

/// Rods of 200 mm and 100 g, one hung on the other, all turning about y. At zero they lie along x.
fn chain(n: usize) -> (Assembly, Vec<CompId>, Vec<JointId>) {
    let mut a = Assembly::new();
    let base = a.part("Base");
    a.set_ground(base, true).unwrap();
    let (mut on, mut at, mut c, mut j) = (base, Vec3::ZERO, vec![base], vec![]);
    for i in 0..n {
        let rod = a.part(format!("Rod {i}"));
        a.set_world(rod, Place::shift(200.0 * i as f64, 0.0, 0.0)).unwrap();
        j.push(a.tie(Kind::Turning.between(Connector::along(on, at, Vec3::Y), Connector::along(rod, Vec3::ZERO, Vec3::Y))).unwrap());
        c.push(rod);
        (on, at) = (rod, Vec3::new(200.0, 0.0, 0.0));
    }
    assert!(a.solve().ok);
    (a, c, j)
}
fn rod() -> Weight { Weight::block(100.0, Vec3::new(200.0, 1e-3, 1e-3), Vec3::new(100.0, 0.0, 0.0)) }

#[test]
fn a_solid_weighs_what_a_box_weighs() {
    let (s, at) = (Vec3::new(20.0, 30.0, 50.0), Vec3::new(1000.0, -3.0, 7.0));
    let p = |x: f64, y: f64, z: f64| at + Vec3::new(x * s.x, y * s.y, z * s.z) * 0.5;
    // two triangles for each side, all seen the same way from outside
    let mut t = vec![];
    for k in 0..3 { for e in [-1.0, 1.0] {
        let q = |a: f64, b: f64| { let mut v = [0.0; 3]; (v[k], v[(k + 1) % 3], v[(k + 2) % 3]) = (e, a * e, b); p(v[0], v[1], v[2]) };
        t.push([q(-1.0, -1.0), q(1.0, -1.0), q(1.0, 1.0)]);
        t.push([q(-1.0, -1.0), q(1.0, 1.0), q(-1.0, 1.0)]);
    } }
    let (w, b) = (Weight::solid(t.clone(), 80.0).unwrap(), Weight::block(80.0, s, at));
    assert!(w.middle.dist(b.middle) < 1e-9);
    for i in 0..6 { assert!((w.about[i] - b.about[i]).abs() < 1e-6 * b.about[0], "{:?} {:?}", w.about, b.about); }
    // turned first and weighed then, or the other way round
    let place = Place { at: Vec3::new(5.0, 6.0, 7.0), ..Place::turned(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0), 50.0).unwrap() };
    let (one, two) = (Weight::solid(t.iter().map(|t| t.map(|p| place.point(p))), 80.0).unwrap(), w.moved(&place));
    assert!(one.middle.dist(two.middle) < 1e-9);
    for i in 0..6 { assert!((one.about[i] - two.about[i]).abs() < 1e-6 * b.about[0], "{:?} {:?}", one.about, two.about); }
    // two halves are a whole
    let half = |k: f64| Weight::block(40.0, Vec3::new(10.0, 30.0, 50.0), at + Vec3::new(5.0 * k, 0.0, 0.0));
    let both = half(-1.0).plus(&half(1.0));
    for i in 0..6 { assert!((both.about[i] - b.about[i]).abs() < 1e-6 * b.about[0]); }
    assert!(Weight::solid([], 1.0).is_none() && Weight::solid([[Vec3::X; 3]], 1.0).is_none());
}

#[test]
fn an_arm_on_a_motor_weighs_what_it_should() {
    let (a, c, j) = chain(1);
    let mut m = Machine::new(&a, &[j[0].into()], &[(c[1], rod())], DOWN).unwrap();
    let f = m.feel();
    // m l²/3, and m g l/2. About y the right hand turns x down, so its weight pulls it onwards
    near(f.mass[0], 0.1 * 0.04 / 3.0, 1e-6, "mass");
    near(f.load[0], 0.1 * EARTH * 0.1, 1e-9, "weight");
    // turned by 60° only half of the lever is left
    m.go(1e-3, &[(60f64.to_radians(), 0.0)]);
    near(m.feel().load[0], 0.05 * 0.1 * EARTH, 1e-9, "weight at 60°");
}

#[test]
fn a_loose_rod_swings_like_a_pendulum() {
    let (mut a, c, j) = chain(1);
    a.go(j[0], 88.0).unwrap();
    let mut m = Machine::new(&a, &[], &[(c[1], rod())], DOWN).unwrap();
    m.rubs = 0.0;
    let down = 90f64.to_radians();
    let (dt, mut t, mut last, mut hits) = (1e-3, 0.0, m.at[0] - down, vec![]);
    while hits.len() < 5 { m.go(dt, &[]); t += dt; let x = m.at[0] - down; if last < 0.0 && x >= 0.0 { hits.push(t - dt * x / (x - last)); } last = x; assert!(t < 10.0); }
    near((hits[4] - hits[0]) / 4.0, std::f64::consts::TAU * (2.0f64 * 0.2 / (3.0 * EARTH)).sqrt(), 1e-3, "one swing");
}

#[test]
fn nothing_gets_lost_or_made() {
    // three rods on each other tumble as wildly as it gets
    let (a, c, _) = chain(3);
    let w: Vec<_> = c[1..].iter().map(|c| (*c, rod())).collect();
    let mut last = f64::MAX;
    for dt in [1e-3, 2.5e-4] {
        let mut m = Machine::new(&a, &[], &w, DOWN).unwrap();
        m.rubs = 0.0;
        let from = m.energy();
        let (mut worst, mut fast) = (0.0f64, 0.0f64);
        for _ in 0..(1.0 / dt) as usize { m.go(dt, &[]); worst = worst.max((m.energy() - from).abs()); fast = fast.max(m.speed[2].abs()); }
        assert!(fast > 5.0);
        // the whole fall is about 0.9 J
        assert!(worst < 0.05 * (dt / 1e-3).max(0.3) && worst < 0.5 * last, "{worst} J wrong with steps of {dt} s");
        last = worst;
    }
}

#[test]
fn what_is_driven_feels_what_hangs_loose_on_it() {
    // the shaft holds rod 1, rod 2 hangs loose at its end. Held still, the shaft feels all of it
    let (a, c, j) = chain(2);
    let w = [(c[1], rod()), (c[2], rod())];
    let mut m = Machine::new(&a, &[j[0].into()], &w, DOWN).unwrap();
    let f = m.feel();
    // rod 2 falls about its joint: there it holds only a quarter of its weight
    near(f.load[0], 0.1 * EARTH * 0.1 + 0.1 * EARTH / 4.0 * 0.2, 1e-6, "weight");
    // and only a quarter of its mass goes along
    near(f.mass[0], 0.1 * 0.04 / 3.0 + 0.1 / 4.0 * 0.04, 1e-6, "mass");
    // it comes to rest hanging down, and then the shaft carries all of its weight
    m.rubs = 8.0;
    for _ in 0..4000 { m.go(1e-3, &[(0.0, 0.0)]); }
    near(m.at[1].rem_euclid(std::f64::consts::TAU), 90f64.to_radians(), 1e-3, "hangs down");
    near(m.feel().load[0], 0.1 * EARTH * 0.1 + 0.1 * EARTH * 0.2, 1e-3, "weight at rest");
}

#[test]
fn spinning_things_pull_outwards() {
    // a slide that sticks out of a turning arm: r w² pulls it out, and going out it brakes the arm with 2 m r v w
    let mut a = Assembly::new();
    let c = ["Base", "Arm", "Slide"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    let j = a.tie(Kind::Turning.between(Connector::along(c[0], Vec3::ZERO, Vec3::Z), Connector::along(c[1], Vec3::ZERO, Vec3::Z))).unwrap();
    let k = a.tie(Kind::Sliding.between(Connector::along(c[1], Vec3::ZERO, Vec3::X), Connector::along(c[2], Vec3::ZERO, Vec3::X)).limits(0.0, 500.0)).unwrap();
    assert!(a.solve().ok);
    a.go(k, 300.0).unwrap();
    let mut m = Machine::new(&a, &[j.into(), k.into()], &[(c[2], Weight::point(200.0, Vec3::ZERO))], DOWN).unwrap();
    m.go(0.0, &[(0.0, 10.0), (0.3, 2.0)]);
    let f = m.feel();
    near(f.load[1], 0.2 * 0.3 * 100.0, 1e-4, "outwards");
    near(f.load[0], -2.0 * 0.2 * 0.3 * 2.0 * 10.0, 1e-4, "against the turn");
    near(f.mass[0], 0.2 * 0.09, 1e-9, "mass");
    assert!((f.mass[1]).abs() < 1e-12);
}

#[test]
fn a_crank_feels_the_piston() {
    // crank 30, rod 100, a piston of 500 g going along x. Its speed for a turn: known from the way x(t)
    let mut a = Assembly::new();
    let c = ["Block", "Crank", "Rod", "Piston"].map(|n| a.part(n));
    a.set_ground(c[0], true).unwrap();
    a.set_world(c[2], Place::shift(30.0, 0.0, 0.0)).unwrap();
    a.set_world(c[3], Place::shift(130.0, 0.0, 0.0)).unwrap();
    let z = |c: CompId, x: f64| Connector::along(c, Vec3::new(x, 0.0, 0.0), Vec3::Z);
    let j = a.tie(Kind::Turning.between(z(c[0], 0.0), z(c[1], 0.0))).unwrap();
    a.tie(Kind::Turning.between(z(c[1], 30.0), z(c[2], 0.0))).unwrap();
    a.tie(Kind::Turning.between(z(c[2], 100.0), z(c[3], 0.0))).unwrap();
    a.tie(Kind::Sliding.between(Connector::along(c[0], Vec3::ZERO, Vec3::X), Connector::along(c[3], Vec3::ZERO, Vec3::X))).unwrap();
    assert!(a.solve().ok);
    let mut m = Machine::new(&a, &[j.into()], &[(c[3], Weight::point(500.0, Vec3::ZERO))], Vec3::X).unwrap();
    let x = |t: f64| 0.03 * t.cos() + (0.01 - (0.03 * t.sin()).powi(2)).sqrt();
    let (h, w) = (1e-4, 50.0);
    let mut before = 0.0;
    for i in 1..200 {
        let t = 0.05 * f64::from(i);
        m.go(0.001, &[(t, w)]);
        let f = m.feel();
        let (d, dd) = ((x(t + h) - x(t - h)) / (2.0 * h), (x(t + h) - 2.0 * x(t) + x(t - h)) / (h * h));
        assert!((f.mass[0] - 0.5 * d * d).abs() < 1e-9, "mass at {t}");
        assert!((f.load[0] - (0.5 * EARTH * d - 0.5 * d * dd * w * w)).abs() < 2e-5, "load at {t}: {} {}", f.load[0], 0.5 * EARTH * d - 0.5 * d * dd * w * w);
        before = t;
    }
    assert!(before > 6.3);
}

#[test]
fn ends_hold() {
    let (mut a, c, j) = chain(2);
    a.set_limits(j[0], Some(-10.0), Some(45.0)).unwrap();
    a.set_limits(j[1], Some(-30.0), Some(30.0)).unwrap();
    let mut m = Machine::new(&a, &[], &[(c[1], rod()), (c[2], rod())], DOWN).unwrap();
    let from = m.energy();
    for _ in 0..3000 { m.go(1e-3, &[]); let s = m.shown(); assert!(s[0] <= 45.0 + 1e-9 && s[1].abs() <= 30.0 + 1e-9 && m.energy() < from + 0.01, "{s:?}"); }
    // both lie at their lower ends, still
    near(m.shown()[0], 45.0, 1e-6, "first");
    near(m.shown()[1], 30.0, 1e-6, "second");
    assert!(m.speed.iter().all(|v| v.abs() < 1e-6), "{:?}", m.speed);
    // something that is led there tells so
    let mut m = Machine::new(&a, &[j[0].into()], &[(c[1], rod())], DOWN).unwrap();
    assert_eq!(m.feel().ends, [[false, false]]);
    m.go(1e-3, &[(1.0, 3.0)]);
    assert_eq!(m.feel().ends, [[false, true]]);
    near(m.shown()[0], 45.0, 1e-9, "no further");
    m.go(1e-3, &[(0.5, -3.0)]);
    assert_eq!(m.feel().ends, [[false, false]]);
}

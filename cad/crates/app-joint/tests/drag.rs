//! Dragging: smooth, never past a limit, and back the same way.

mod common;
use app_joint::*;
use common::made::arm;
use common::*;

fn tip(a: &Assembly, c: CompId) -> Vec3 { a.world(c).point(v(87.0, 0.0, 0.0)) }

#[test]
fn an_arm_by_its_tip() {
    let (mut a, c, j) = arm();
    let (r, z) = { let r = f64::to_radians; (150.0 * r(62.0).cos() + 130.0 * r(-22.0).cos() + 87.0 * r(-66.0).cos(), 95.0 + 150.0 * r(62.0).sin() + 130.0 * r(-22.0).sin() + 87.0 * r(-66.0).sin()) };
    let p = tip(&a, c[4]);
    close(p, v(r * f64::to_radians(-28.0).cos(), r * f64::to_radians(-28.0).sin(), z), 1e-10, "the tip by hand");
    let before = a.clone();
    let mut d = Drag::new(c[4], p);
    let mut most = 0.0f64;
    for i in 0..=400 {
        let t = f64::from(i) / 400.0 * std::f64::consts::TAU;
        let to = p + v(60.0 * t.sin(), 80.0 * (1.0 - t.cos()), 50.0 * (2.0 * t).sin());
        let s = d.step(&mut a, to);
        assert!(s.ok && s.rest && s.off < 0.01, "{i}: {s:?}");
        close(tip(&a, c[4]), s.at, 1e-9, "the grip");
        holds(&a, 1e-9, 1e-9, "while dragging");
        most = most.max(s.moved);
    }
    assert!(most < 6.0, "it jumped by {most}");
    let s = d.step(&mut a, p);
    assert!(s.off < 1e-6);
    for (j, k) in a.joints().iter().zip(before.joints()) { near(j.now(), k.now(), 1e-5, "back where it was"); }
    // far out of reach it points there and stops
    let mut d = Drag::new(c[4], tip(&a, c[4]));
    let far = v(900.0, 100.0, 400.0);
    let s = d.step(&mut a, far);
    assert!(s.ok && s.rest, "{s:?}");
    let top = v(0.0, 0.0, 95.0);
    near(s.off, far.dist(top) - 367.0, 1e-3, "stretched out");
    close(tip(&a, c[4]), top + (far - top).normalized().unwrap() * 367.0, 1e-2, "in one line");
    let _ = j;
}

#[test]
fn a_limit_stops_it_and_lets_it_go() {
    let (mut a, c, j) = arm();
    a.set_limits(j[0], Some(-60.0), Some(10.0)).unwrap();
    let p = tip(&a, c[4]);
    let r = p.x.hypot(p.y);
    let mut d = Drag::new(c[4], p);
    for back in [false, true] {
        for i in 0..=120 {
            let t = f64::from(if back { 120 - i } else { i }) - 28.0;
            let to = v(r * t.to_radians().cos(), r * t.to_radians().sin(), p.z);
            let s = d.step(&mut a, to);
            assert!(s.ok && s.rest, "{t}: {s:?}");
            holds(&a, 1e-9, 1e-9, "at the limit");
            assert_eq!(s.stops.contains(&j[0].val(0)), t > 10.01 && s.off > 0.1, "{t}: {s:?}");
            if t < 10.0 { assert!(s.off < 0.01, "{t}: {s:?}"); }
        }
    }
}

#[test]
fn numbers_and_loose_parts() {
    let (mut a, c, j) = arm();
    let mut d = Drag::value(j[2]);
    for t in 0..=300 { let s = d.step(&mut a, -84.0 - f64::from(t)); near(a.joint(j[2]).unwrap().now(), (-84.0 - f64::from(t)).max(-145.0), 1e-12, "a slider"); assert_eq!(s.stops.is_empty(), t <= 61); }
    // without the ground the oldest one stays, and pulled itself it takes the others along
    a.set_ground(c[0], false).unwrap();
    let (base, p) = (a.world(c[0]), tip(&a, c[4]));
    let s = Drag::new(c[4], p).step(&mut a, p + v(5.0, 5.0, 5.0));
    assert!(s.ok && s.off < 0.01 && a.world(c[0]) == base, "{s:?}");
    let p = tip(&a, c[4]);
    let s = Drag::new(c[0], v(1.0, 2.0, 3.0)).step(&mut a, v(11.0, 2.0, 3.0));
    assert!(s.ok && s.off == 0.0);
    close(tip(&a, c[4]), p + v(10.0, 0.0, 0.0), 1e-10, "all come along");
    let s = Drag::new(c[4], p).whole().step(&mut a, Target::Line { from: v(0.0, 7.0, 0.0), along: X });
    assert!(s.ok && s.off < 1e-9);
    close(a.world(c[0]).at, v(10.0, 7.0 - p.y, -p.z), 1e-10, "along the screen");
}

/// All numbers of an assembly.
fn numbers(a: &Assembly) -> Vec<f64> { a.joints().iter().flat_map(|j| j.values().iter().map(|v| v.now)).collect() }

/// Thousands of small steps on a way that never repeats: nothing drifts, nothing jumps, and back at the beginning all is as it was.
#[test]
fn thousands_of_steps() {
    let (arm, c, _) = arm();
    let (tower, top) = common::made::tower();
    let (six, plate, _) = common::made::stewart();
    for (what, a, c, grip, wide, steps) in [("arm", arm, c[4], v(87.0, 0.0, 0.0), 40.0, 8000), ("tower", tower, top, v(20.0, 3.0, 0.0), 60.0, 2500), ("six legs", six, plate, v(40.0, 10.0, 0.0), 22.0, 2500)] {
        let mut a = a;
        assert!(a.solve().ok);
        let start = a.clone();
        let p = a.world(c).point(grip);
        let mut d = Drag::new(c, p);
        // a sum of circles that do not fit together
        let way = |t: f64| p + v(wide * (0.6 * (t).sin() + 0.4 * (2.7 * t).sin()), wide * (0.5 * (1.3 * t).sin() + 0.5 * (0.7 * t).sin()), wide * (0.4 * (1.9 * t).sin() + 0.3 * (0.4 * t).sin()));
        let (mut last, mut before, mut at) = (p, numbers(&a), p);
        let mut worst = 0.0f64;
        for i in 1..=steps {
            let to = way(f64::from(i) * 0.01);
            let s = d.step(&mut a, to);
            assert!(s.ok && s.rest, "{what}, step {i}: {s:?}");
            // it goes about as far as it is pulled
            let pulled = to.dist(last);
            worst = worst.max(s.moved / pulled.max(1e-3));
            assert!(s.moved <= 12.0 * pulled + 1e-6, "{what}, step {i}: {} for {pulled}", s.moved);
            (last, at) = (to, s.at);
            if i % 50 == 0 { holds(&a, 1e-9, 1e-9, &format!("{what}, step {i}")); }
            if i == steps / 2 { before = numbers(&a); }
        }
        close(at, a.world(c).point(grip), 1e-9, "the grip");
        // where it was half way on it is again when it is pulled there again, and at the beginning as in the beginning
        for i in (steps / 2..steps).rev() { assert!(d.step(&mut a, way(f64::from(i) * 0.01)).ok); }
        for (p, q) in numbers(&a).iter().zip(&before) { near(*p, *q, 1e-4, &format!("{what}, half way back")); }
        for i in (0..=steps / 2).rev() { assert!(d.step(&mut a, way(f64::from(i) * 0.01)).ok); }
        for (p, q) in numbers(&a).iter().zip(numbers(&start)) { near(*p, q, 1e-4, &format!("{what}, back at the beginning")); }
        println!("{what}: the furthest part moved at most {worst:.1} times as far as the hand");
    }
}

/// Where an arm is stretched, or a crank at its dead point, a held hand holds still and a small motion stays a small one.
#[test]
fn no_shaking_where_it_ends() {
    let (mut a, c, j) = arm();
    let top = v(0.0, 0.0, 95.0);
    let out = v(0.8, -0.35, 0.35).normalized().unwrap();
    let mut d = Drag::new(c[4], tip(&a, c[4]));
    // out through the end of its reach and back in, in steps of a tenth of a mm
    let far = |i: i32| top + out * (357.0 + 0.1 * f64::from(if i <= 200 { i } else { 400 - i }));
    d.step(&mut a, far(0));
    let mut angles = vec![];
    let mut last = a.joint(j[2]).unwrap().now();
    for i in 0..=400 {
        let s = d.step(&mut a, far(i));
        let r = 357.0 + 0.1 * f64::from(if i <= 200 { i } else { 400 - i });
        assert!(s.ok && s.rest, "{i}: {s:?}");
        near(s.off, (r - 367.0).max(0.0), 1e-3, "as near as it comes");
        let e = a.joint(j[2]).unwrap().now();
        // near the end the elbow goes with the root of what is left, but never by a jump
        assert!((e - last).abs() < 4.0, "{i}: from {last} to {e}");
        angles.push(e);
        last = e;
        holds(&a, 1e-9, 1e-9, "at the end of its reach");
        // held there it does not move at all
        for _ in 0..3 { let s = d.step(&mut a, far(i)); assert!(s.moved < 1e-4, "{i}: {s:?}"); }
    }
    for i in 0..200 { near(angles[i], angles[400 - i], 2e-2, "in as it went out"); }
    // a piston pulled past both ends of its way, again and again
    let mut a = Assembly::new();
    let [g, k, r, p] = ["Cylinder", "Crank", "Rod", "Piston"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    a.set_world(k, Place::turned(Vec3::ZERO, Z, 60.0).unwrap()).unwrap();
    a.set_world(r, Place::shift(10.0, 17.0, 0.0)).unwrap();
    a.set_world(p, Place::shift(75.0, 0.0, 0.0)).unwrap();
    let crank = a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(k, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(k, 20.0, 0.0, 0.0), on(r, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(r, 70.0, 0.0, 0.0), on(p, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Sliding.between(Connector::new(g, Vec3::ZERO, X, Y), Connector::new(p, Vec3::ZERO, X, Y))).unwrap();
    assert!(a.solve().ok);
    let x = a.world(p).at.x;
    let mut d = Drag::new(p, a.world(p).at);
    let mut last = a.joint(crank).unwrap().now();
    let begin = ((x - 70.0) / 26.0).asin();
    for i in 0..=2000 {
        let to = 70.0 + 26.0 * (begin + f64::from(i) * 0.02).sin();
        let s = d.step(&mut a, v(to, 0.0, 0.0));
        assert!(s.ok);
        near(a.world(p).at.x, to.clamp(50.0, 90.0), 2e-3, "the piston");
        let now = a.joint(crank).unwrap().now();
        assert!((now - last).abs() < 16.0, "{i}: the crank jumps from {last} to {now}");
        last = now;
    }
    d.step(&mut a, v(x, 0.0, 0.0));
    holds(&a, 1e-9, 1e-9, "the piston");
}

#[test]
fn along_the_screen() {
    // what is under the mouse is a line: the grip goes to where it is nearest, and stays on it
    let (mut a, c, _) = arm();
    let p = tip(&a, c[4]);
    let eye = v(300.0, -900.0, 600.0);
    let mut d = Drag::new(c[4], p);
    for i in 0..=100 {
        let through = p + v(0.5, 0.1, 0.4) * f64::from(i);
        let s = d.step(&mut a, Target::Line { from: eye, along: through - eye });
        assert!(s.ok && s.rest && s.off < 1e-6, "{i}: {s:?}");
        let u = (through - eye).normalized().unwrap();
        near((s.at - eye).cross(u).norm(), 0.0, 1e-6, "on the line");
        // it does not wander off along the line
        assert!(s.at.dist(p) < 1.5 * through.dist(p) + 1.0, "{i}");
        holds(&a, 1e-9, 1e-9, "along the screen");
    }
}

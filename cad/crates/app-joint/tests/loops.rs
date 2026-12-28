//! Loops against closed formulas, over a full turn.

mod common;
use app_joint::*;
use common::*;

/// Two circles: the crossing on the left of the way from `p` to `q`.
fn cross(p: (f64, f64), r: f64, q: (f64, f64), s: f64) -> (f64, f64) {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let d = dx.hypot(dy);
    let a = (r * r - s * s + d * d) / (2.0 * d);
    let h = (r * r - a * a).max(0.0).sqrt();
    (p.0 + (a * dx - h * dy) / d, p.1 + (a * dy + h * dx) / d)
}

/// Ground, crank, coupler and rocker, laid out for a crank angle of `t` degrees.
fn four_bar(ground: f64, crank: f64, coupler: f64, rocker: f64) -> (Assembly, [CompId; 4], [JointId; 4]) {
    let mut a = Assembly::new();
    let [g, c, k, r] = ["Frame", "Crank", "Coupler", "Rocker"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    // put down near to where they belong
    a.set_world(c, Place { at: v(0.0, 0.0, 0.0), ..Place::turned(Vec3::ZERO, Z, 50.0).unwrap() }).unwrap();
    a.set_world(r, Place { at: v(ground, 0.0, 0.0), ..Place::turned(Vec3::ZERO, Z, 80.0).unwrap() }).unwrap();
    a.set_world(k, Place { at: v(crank * 0.64, crank * 0.77, 0.0), ..Place::turned(Vec3::ZERO, Z, 10.0).unwrap() }).unwrap();
    let j = [
        a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(c, 0.0, 0.0, 0.0)).name("Motor")).unwrap(),
        a.tie(Kind::Turning.between(on(c, crank, 0.0, 0.0), on(k, 0.0, 0.0, 0.0))).unwrap(),
        a.tie(Kind::Turning.between(on(k, coupler, 0.0, 0.0), on(r, rocker, 0.0, 0.0))).unwrap(),
        a.tie(Kind::Turning.between(on(g, ground, 0.0, 0.0), on(r, 0.0, 0.0, 0.0))).unwrap(),
    ];
    (a, [g, c, k, r], j)
}

#[test]
fn four_bar_over_a_full_turn() {
    let (l0, l1, l2, l3) = (100.0, 30.0, 90.0, 60.0);
    let (mut a, [_, c, _, r], j) = four_bar(l0, l1, l2, l3);
    let s = a.solve();
    assert!(s.ok, "{s:?}");
    holds(&a, 1e-9, 1e-9, "at the start");
    for t in 50..=770 {
        let t = f64::from(t);
        a.set_drive(j[0], Some(t)).unwrap();
        let s = a.solve();
        assert!(s.ok, "{t}: {s:?}");
        holds(&a, 1e-10, 1e-10, "on the way");
        let p = (l1 * t.to_radians().cos(), l1 * t.to_radians().sin());
        let q = cross(p, l2, (l0, 0.0), l3);
        close(a.world(c).point(v(l1, 0.0, 0.0)), v(p.0, p.1, 0.0), 1e-10, "end of the crank");
        close(a.world(r).point(v(l3, 0.0, 0.0)), v(q.0, q.1, 0.0), 1e-9, "end of the rocker");
        near(a.joint(j[0]).unwrap().now(), t, 1e-12, "the motor counts full turns");
    }
}

#[test]
fn slider_crank_over_a_full_turn() {
    let (r, l) = (20.0, 70.0);
    let mut a = Assembly::new();
    let [g, c, k, s] = ["Cylinder", "Crank", "Rod", "Piston"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    a.set_world(s, Place::shift(90.0, 0.0, 0.0)).unwrap();
    let motor = a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(c, 0.0, 0.0, 0.0)).name("Motor")).unwrap();
    a.tie(Kind::Turning.between(on(c, r, 0.0, 0.0), on(k, 0.0, 0.0, 0.0))).unwrap();
    a.tie(Kind::Turning.between(on(k, l, 0.0, 0.0), on(s, 0.0, 0.0, 0.0))).unwrap();
    let slide = a.tie(Kind::Sliding.between(Connector::new(g, Vec3::ZERO, X, Y), Connector::new(s, Vec3::ZERO, X, Y)).name("Bore")).unwrap();
    assert!(a.solve().ok);
    let top = r + l;
    near(a.joint(slide).unwrap().now(), top, 1e-10, "stretched out at the start");
    // from the dead point it goes on in the way the motor turns
    for t in 1..=720 {
        let t = f64::from(t);
        a.set_drive(motor, Some(t)).unwrap();
        assert!(a.solve().ok);
        let (s, c) = t.to_radians().sin_cos();
        near(a.joint(slide).unwrap().now(), r * c + (l * l - r * r * s * s).sqrt(), 1e-10, "the piston");
        holds(&a, 1e-10, 1e-10, "on the way");
    }
    // pulled at the piston it goes as far as the crank lets it
    a.set_drive(motor, None).unwrap();
    a.drive(motor, 760.0).unwrap();
    a.set_drive(motor, None).unwrap();
    let range = a.range(slide).unwrap();
    near(range.hi.unwrap(), top, 1e-7, "furthest out");
    near(range.lo.unwrap(), l - r, 1e-7, "furthest in");
    assert!(range.lo_stops.is_empty() && range.hi_stops.is_empty(), "the rod holds it, no limit");
    let e = a.drive(slide, 95.0).unwrap_err();
    near(e.reach.unwrap(), top, 1e-5, "how far it gets");
    assert_eq!(e.why, "“Bore” only gets to 90 mm: the parts do not let it go further.");
    let range = a.range(motor).unwrap();
    assert_eq!((range.lo, range.hi), (None, None), "the crank goes round and round");
}

/// Both sides of a parallelogram stay alike, also where it is flat and could fold into a crossed one.
#[test]
fn parallelogram_over_two_turns() {
    for by in [1.0, 7.0, 45.0, 60.0] {
        let (mut a, [_, c, k, r], j) = four_bar(100.0, 40.0, 100.0, 40.0);
        assert!(a.solve().ok);
        a.drive(j[0], 60.0).unwrap();
        // first to where the coupler lies along the ground
        if (a.world(r).point(X).y - a.world(c).point(X).y).abs() > 1e-6 { panic!("it begins crossed"); }
        let mut t = 60.0;
        while t < 800.0 {
            t += by;
            a.set_drive(j[0], Some(t)).unwrap();
            assert!(a.solve().ok, "{t}");
            holds(&a, 1e-9, 1e-9, "on the way");
            let (s, co) = (t.to_radians().sin(), t.to_radians().cos());
            // lying flat the joints hold to the last digit over a little way, so there the place itself is only known to half as many
            let e = if s.abs() < 1e-3 { 1e-6 } else { 1e-9 };
            close(a.world(r).point(v(40.0, 0.0, 0.0)), v(100.0 + 40.0 * co, 40.0 * s, 0.0), e, &format!("the other side at {t}° in steps of {by}°"));
            close(a.world(k).dir(X), X, e, "the coupler stays level");
        }
    }
}

#[test]
fn scissor_lift() {
    for n in [1, 3, 8, 24] {
        let (mut a, top, foot) = common::made::scissor(n);
        let s = a.solve();
        assert!(s.ok && s.moved < 1e-9, "{n}: {s:?}");
        for t in [40.0f64, 55.0, 70.0, 20.0, 5.0, 30.0] {
            a.drive(foot, t).unwrap();
            holds(&a, 1e-9, 1e-9, "lifted");
            near(a.world(top).at.y, n as f64 * 100.0 * t.to_radians().sin(), 1e-9 * n as f64, "the height of the platform");
            near(a.world(top).at.x, 0.0, 1e-9 * n as f64, "it goes straight up");
        }
    }
}

/// A platform on six legs: put somewhere, its legs have to be as long as the distances say, and from the lengths it gets back there.
#[test]
fn stewart_platform() {
    let (mut a, top, slides) = common::made::stewart();
    assert!(a.solve().ok);
    let mut rnd = Rnd(4);
    for round in 0..40 {
        let p = Place { at: v(rnd.between(-20.0, 20.0), rnd.between(-20.0, 20.0), 150.0 + rnd.between(-20.0, 20.0)), ..Place::turned(Vec3::ZERO, rnd.vec(1.0), rnd.between(-12.0, 12.0)).unwrap() };
        // first pulled there by its point and two directions
        let aim = Aim::new(top, Vec3::ZERO, p.at).along(Z, p.dir(Z)).side(X, p.dir(X));
        let r = a.reach(&aim).unwrap();
        assert!(r.ok, "{round}: {r:?}");
        holds(&a, 1e-9, 1e-9, "pulled there");
        let long: Vec<f64> = slides.iter().map(|&s| a.joint(s).unwrap().now()).collect();
        for (i, l) in long.iter().enumerate() {
            let pair = (i / 2) as f64 * 120.0;
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let (u, w) = ((pair + side * 15.0).to_radians(), (pair + side * 45.0).to_radians());
            near(*l, v(120.0 * u.cos(), 120.0 * u.sin(), 0.0).dist(p.point(v(80.0 * w.cos(), 80.0 * w.sin(), 0.0))), 1e-9, "a leg");
        }
        // then somewhere else, and back by the lengths of the legs alone
        let mut b = a.clone();
        b.reach(&Aim::new(top, Vec3::ZERO, v(0.0, 0.0, 150.0)).along(Z, Z).side(X, X)).unwrap();
        for (s, l) in slides.iter().zip(&long) { b.set_drive(*s, Some(*l)).unwrap(); }
        assert!(b.solve().ok);
        holds(&b, 1e-9, 1e-9, "by its legs");
        close(b.world(top).at, p.at, 1e-8, "back in place");
        assert!(b.world(top).angle_to(&p) < 1e-8);
    }
}

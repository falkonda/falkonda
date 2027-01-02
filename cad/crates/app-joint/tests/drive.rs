//! Numbers that are set, ranges, and motions over time.

mod common;
use app_joint::*;
use common::made::arm;
use common::*;

#[test]
fn a_number_goes_where_it_is_told() {
    let (mut a, c, j) = arm();
    let s = a.drive(j[1], 90.0).unwrap();
    assert!(s.ok && s.moved > 50.0);
    near(a.joint(j[1]).unwrap().now(), 90.0, 0.0, "exactly");
    assert_eq!(a.joint(j[1]).unwrap().values()[0].drive, Some(90.0));
    holds(&a, 1e-12, 1e-12, "driven");
    let e = a.drive(j[1], 300.0).unwrap_err();
    assert_eq!((e.why.english(), e.reach, e.joints), ("300° is above its upper limit of 204°.", Some(204.0), vec![j[1]]));
    assert_eq!(a.drive(j[1], -30.0).unwrap_err().why, "-30° is below its lower limit of -24°.");
    near(a.joint(j[1]).unwrap().now(), 90.0, 0.0, "it stays");
    // what is held stays held while others are pulled, until it is let go
    let p = a.world(c[4]).at;
    let mut d = Drag::new(c[4], p);
    d.step(&mut a, p + v(20.0, 0.0, -20.0));
    near(a.joint(j[1]).unwrap().now(), 90.0, 0.0, "held");
    a.set_drive(j[1], None).unwrap();
    d.step(&mut a, p + v(40.0, 0.0, -40.0));
    assert!((a.joint(j[1]).unwrap().now() - 90.0).abs() > 0.5);
    // only going there leaves it free
    a.go(j[1], 45.0).unwrap();
    assert_eq!((a.joint(j[1]).unwrap().now(), a.joint(j[1]).unwrap().values()[0].drive), (45.0, None));
    for bad in [f64::NAN, f64::INFINITY, 1e12] { assert!(a.drive(j[1], bad).is_err() && a.go(j[1], bad).is_err()); }
    assert_eq!(a.drive(j[1].val(1), 0.0).unwrap_err().why, "This joint has no such number.");
    a.set_on(j[1], false).unwrap();
    assert_eq!(a.drive(j[1], 0.0).unwrap_err().why, "“Shoulder” cannot move: it is switched off.");
    a.remove_joint(j[1]);
    assert_eq!(a.drive(j[1], 0.0).unwrap_err().why, "That joint is not there any more.");
}

/// A four-bar in which no side can go round.
fn rocker() -> (Assembly, [JointId; 4]) {
    let (l0, l1, l2, l3) = (100.0, 70.0, 50.0, 60.0);
    let mut a = Assembly::new();
    let [g, c, k, r] = ["Frame", "Crank", "Coupler", "Rocker"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    a.set_world(c, Place::turned(Vec3::ZERO, Z, 60.0).unwrap()).unwrap();
    a.set_world(k, Place::shift(l1 * 0.5, l1 * 0.86, 0.0)).unwrap();
    a.set_world(r, Place { at: v(l0, 0.0, 0.0), ..Place::turned(Vec3::ZERO, Z, 95.0).unwrap() }).unwrap();
    let j = [
        a.tie(Kind::Turning.between(on(g, 0.0, 0.0, 0.0), on(c, 0.0, 0.0, 0.0)).name("Motor")).unwrap(),
        a.tie(Kind::Turning.between(on(c, l1, 0.0, 0.0), on(k, 0.0, 0.0, 0.0))).unwrap(),
        a.tie(Kind::Turning.between(on(k, l2, 0.0, 0.0), on(r, l3, 0.0, 0.0))).unwrap(),
        a.tie(Kind::Turning.between(on(g, l0, 0.0, 0.0), on(r, 0.0, 0.0, 0.0)).name("Rocker")).unwrap(),
    ];
    assert!(a.solve().ok);
    (a, j)
}

#[test]
fn how_far_it_really_goes() {
    // as far as the two other bars reach when they are in one line
    let (mut a, j) = rocker();
    let end = ((100f64.powi(2) + 70f64.powi(2) - 110f64.powi(2)) / (2.0 * 100.0 * 70.0)).acos().to_degrees();
    let r = a.range(j[0]).unwrap();
    near(r.hi.unwrap(), end, 1e-5, "up");
    assert!(r.hi_stops.is_empty());
    // folded the other way: the bars overlap at 10 mm, which is nearer than the crank ever gets, so it goes through to the other side
    near(r.lo.unwrap(), -end, 1e-5, "down");
    let e = a.drive(j[0], 150.0).unwrap_err();
    near(e.reach.unwrap(), end, 1e-4, "how far it gets");
    assert!(e.why.starts_with("“Motor” only gets to ") && e.why.ends_with(": the parts do not let it go further."), "{}", e.why.english());
    // a limit somewhere else in the loop holds it as well
    let now = a.joint(j[3]).unwrap().now();
    a.set_limits(j[3], Some(now - 10.0), Some(now + 5.0)).unwrap();
    let r = a.range(j[0]).unwrap();
    assert_eq!((r.lo_stops.as_slice(), r.hi_stops.as_slice()), (&[j[3].val(0)][..], &[j[3].val(0)][..]));
    let e = a.drive(j[0], r.hi.unwrap() + 1.0).unwrap_err();
    assert!(e.why.ends_with(": “Rocker” is at its limit.") && e.joints == [j[3]], "{}", e.why.english());
    a.drive(j[0], r.hi.unwrap() - 0.01).unwrap();
    holds(&a, 1e-9, 1e-9, "next to the limit");
    // outside of loops it is what the limits say, and a wheel has none
    let (b, _, j) = arm();
    let r = b.range(j[2]).unwrap();
    assert_eq!((r.lo, r.hi, r.lo_stops, r.hi_stops), (Some(-145.0), Some(145.0), vec![j[2].val(0)], vec![j[2].val(0)]));
    let mut b = b;
    b.set_limits(j[2], None, None).unwrap();
    let r = b.range(j[2]).unwrap();
    assert_eq!((r.lo, r.hi), (None, None));
}

#[test]
fn motions_over_time() {
    let (a, c, j) = arm();
    let legs = [Leg::new(j[0], 40.0).and(j[1], 100.0).seconds(2.0), Leg::new(j[2], 0.0).seconds(1.0).even(), Leg::new(j[1], 62.0)];
    let t = a.motion(&legs, 50.0).unwrap();
    assert_eq!((t.shots.len(), t.seconds()), (201, 4.0));
    assert_eq!((t.comps.as_slice(), t.vals.as_slice()), (&c[1..], &[j[0].val(0), j[1].val(0), j[2].val(0)][..]));
    // numbers go softly in the first leg, evenly in the second, and everything holds in every shot
    let mut b = a.clone();
    let (mut last, mut speed) = (a.clone(), 0.0);
    for (i, s) in t.shots.iter().enumerate() {
        t.show(&mut b, s.at);
        holds(&b, 1e-10, 1e-10, "in a shot");
        let d = b.joint(j[0]).unwrap().now() - last.joint(j[0]).unwrap().now();
        assert!((d - speed).abs() < 0.12 && d >= 0.0, "shot {i} jerks: {d} after {speed}");
        speed = d;
        if (101..150).contains(&i) { near(b.joint(j[2]).unwrap().now() - last.joint(j[2]).unwrap().now(), 84.0 / 50.0, 1e-9, "evenly"); }
        last = b.clone();
    }
    near(b.joint(j[0]).unwrap().now(), 40.0, 0.0, "at the end");
    near(b.joint(j[1]).unwrap().now(), 62.0, 0.0, "there and back");
    // between two shots it goes straight, before the beginning and after the end it stands
    t.show(&mut b, 1.01);
    let (p, q) = (&t.shots[50], &t.shots[51]);
    near(b.joint(j[0]).unwrap().now(), (p.values[0] + q.values[0]) / 2.0, 1e-9, "half way");
    holds(&b, 2e-2, 2e-2, "in between it is nearly right");
    t.show(&mut b, -3.0);
    assert_eq!(b.world(c[4]), a.world(c[4]));
    t.show(&mut b, 99.0);
    near(b.joint(j[2]).unwrap().now(), 0.0, 0.0, "the end");
    // what cannot be is refused, and told how far it got
    assert_eq!(a.motion(&[Leg::new(j[2], 200.0)], 25.0).unwrap_err().why, "“Elbow” cannot go to 200°: its limit is 145°.");
    for bad in [a.motion(&[Leg::new(j[2], 9.0).seconds(0.0)], 25.0), a.motion(&[Leg::new(j[2], 9.0)], 0.0), a.motion(&[Leg::new(j[2], f64::NAN)], 25.0), a.motion(&[Leg::new(j[2], 9.0).seconds(1e5)], 1000.0)] { assert!(bad.is_err()); }
    let (b, k) = rocker();
    let e = b.motion(&[Leg::new(k[0], 140.0).even().seconds(2.0)], 25.0).unwrap_err();
    assert!(e.why.starts_with("“Motor” cannot go all the way: after ") && e.why.ends_with(" seconds the parts do not let it go further."), "{}", e.why.english());
}

#[test]
fn home_again() {
    let (mut a, _, j) = arm();
    let at_home = a.clone();
    for (j, v) in j.iter().zip([90.0, 10.0, 20.0, -30.0]) { a.go(*j, v).unwrap(); }
    let t = a.home().unwrap();
    assert!(t.seconds() == 1.0 && t.shots.len() == 61);
    for (j, k) in a.joints().iter().zip(at_home.joints()) { near(j.now(), k.now(), 1e-12, "at rest"); }
    holds(&a, 1e-12, 1e-12, "at home");
    // nothing has a rest value: nothing moves
    let (mut a, _) = rocker();
    let before = a.clone();
    assert!(a.home().unwrap().comps.is_empty());
    assert_eq!(a, before);
}

/// Two motors of one loop led together, and a driven loop that goes on to where it is told in one call of `solve`.
#[test]
fn several_at_once() {
    // five bars: two ways, a motor on each side
    let mut a = Assembly::new();
    let [g, l, m, n, r] = ["Frame", "Left", "Upper left", "Upper right", "Right"].map(|n| a.part(n));
    a.set_ground(g, true).unwrap();
    let put = |a: &mut Assembly, c, x: f64, y: f64, t: f64| a.set_world(c, Place { at: v(x, y, 0.0), ..Place::turned(Vec3::ZERO, Z, t).unwrap() }).unwrap();
    put(&mut a, l, 0.0, 0.0, 120.0);
    put(&mut a, r, 60.0, 0.0, 60.0);
    put(&mut a, m, -30.0, 52.0, 45.0);
    put(&mut a, n, 90.0, 52.0, 135.0);
    let pin = |a: &mut Assembly, p, x: f64, q, y: f64, name: &str| a.tie(Kind::Turning.between(on(p, x, 0.0, 0.0), on(q, y, 0.0, 0.0)).name(name)).unwrap();
    let j = [pin(&mut a, g, 0.0, l, 0.0, "A"), pin(&mut a, g, 60.0, r, 0.0, "B"), pin(&mut a, l, 60.0, m, 0.0, ""), pin(&mut a, r, 60.0, n, 0.0, ""), pin(&mut a, m, 80.0, n, 80.0, "")];
    assert!(a.solve().ok);
    assert_eq!(a.state().free, 2);
    a.drive(j[0], 100.0).unwrap();
    a.drive(j[1], 80.0).unwrap();
    let t = a.motion(&[Leg::new(j[0], 150.0).and(j[1], 100.0), Leg::new(j[0], 80.0).and(j[1], 30.0)], 100.0).unwrap();
    let mut b = a.clone();
    let (mut last, mut most) = (a.clone(), 0.0f64);
    for s in &t.shots {
        t.show(&mut b, s.at);
        // driven numbers are where the motion wants them, not where the assembly was driven to
        for j in [j[0], j[1]] { let now = b.joint(j).unwrap().now(); b.set_drive(j, Some(now)).unwrap(); }
        holds(&b, 1e-9, 1e-9, "led by two");
        let tip = |a: &Assembly| a.world(m).point(v(80.0, 0.0, 0.0));
        // two circles by hand
        let (p, q) = (a_tip(b.joint(j[0]).unwrap().now(), 0.0), a_tip(b.joint(j[1]).unwrap().now(), 60.0));
        near(tip(&b).dist(p), 80.0, 1e-9, "left bar");
        near(tip(&b).dist(q), 80.0, 1e-9, "right bar");
        assert!(tip(&b).y > p.y.min(q.y), "it stays above");
        most = most.max(tip(&b).dist(tip(&last)));
        last = b.clone();
    }
    assert!(most < 5.0, "{most}");
    for (j, v) in [(j[0], 40.0), (j[1], 100.0)] { a.set_drive(j, Some(v)).unwrap(); }
    assert!(a.solve().ok);
    holds(&a, 1e-9, 1e-9, "both at once");
}
fn a_tip(degrees: f64, x: f64) -> Vec3 { v(x + 60.0 * degrees.to_radians().cos(), 60.0 * degrees.to_radians().sin(), 0.0) }
